use serde_json::{Map, Value};
use tern_sdk::wire::Edit;
use tern_sdk::Key;

use crate::autocomplete;
use crate::model::{
    blocks_of, clamped_level, pending_tools, App, Attachment, Entry, ModelChoice, ModelPickerState,
    Msg, Overlay, Tool, ToolStatus,
};
use crate::paste::{self, PasteController, Transition};
use crate::protocol::{
    decode, AgentMessage, CommandsData, Frame, MessagesData, ModelInfo, ModelsData, PromptCommand,
    SessionState, SessionStats, StreamingBehavior, ToolOutput,
};
use crate::rpc::Rpc;

pub fn initial_commands(rpc: &mut Rpc) -> Result<(), String> {
    for command in [
        "get_state",
        "get_messages",
        "get_session_stats",
        "get_commands",
    ] {
        rpc.send_simple(command)?;
    }
    Ok(())
}

fn send(rpc: &mut Rpc, app: &mut App, command: &str, payload: Map<String, Value>) {
    if let Err(error) = rpc.send(command, payload) {
        app.set_note(error);
    }
}

fn send_simple(rpc: &mut Rpc, app: &mut App, command: &str) {
    if let Err(error) = rpc.send_simple(command) {
        app.set_note(error);
    }
}

fn string_fields(pairs: &[(&str, &str)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), Value::String((*value).to_string())))
        .collect()
}

/// Folds one RPC frame into the app. `now_ms` is the wall clock the caller
/// reads once per batch, the single time source for tool-call timing.
pub fn apply_frame(app: &mut App, frame: Frame, now_ms: u64) {
    match frame {
        Frame::Response {
            command,
            success,
            data,
            error,
        } => apply_response(app, &command, success, &data, error.as_deref(), now_ms),
        Frame::AgentStart => {
            app.streaming = true;
            app.turn_started_at_ms = Some(now_ms);
            app.reset_rate();
            app.dirty = true;
        }
        Frame::AgentEnd => {
            app.streaming = false;
            app.turn_started_at_ms = None;
            app.reset_rate();
            app.dirty = true;
        }
        Frame::MessageStart { message } => apply_message_start(app, &message, now_ms),
        Frame::MessageUpdate {
            message,
            output_tokens,
        } => {
            app.replace_streaming(
                blocks_of(&message),
                message.error_message.clone(),
                None,
                now_ms,
            );
            if let Some(tokens) = output_tokens {
                app.record_output_rate(now_ms, tokens);
            }
            ensure_pending_tools(app, &message);
        }
        Frame::MessageEnd { message } => {
            app.streaming = false;
            if message.role == "assistant" {
                app.replace_streaming(
                    blocks_of(&message),
                    message.error_message.clone(),
                    Some(message.aborted()),
                    now_ms,
                );
                app.needs_stats_refresh = true;
            }
            ensure_pending_tools(app, &message);
            app.dirty = true;
        }
        Frame::ToolExecutionStart {
            tool_call_id,
            tool_name,
            args,
        } => {
            // The call was announced by the assistant message; the start
            // event only settles its timing.
            let id = tool_call_id;
            app.ensure_tool(Tool::new(id.clone(), tool_name, args));
            app.update_tool(&id, |tool| {
                tool.started_at_ms = Some(now_ms);
            });
        }
        Frame::ToolExecutionUpdate {
            tool_call_id,
            partial_result,
        } => {
            let decoded = decode::<ToolOutput>(&partial_result);
            let output = decoded
                .as_ref()
                .map(ToolOutput::text)
                .unwrap_or_else(|| tool_result_text(&partial_result));
            if output.is_empty() {
                return;
            }
            app.update_tool(&tool_call_id, |tool| {
                tool.output = output;
                tool.partial = true;
                if let Some(decoded) = &decoded {
                    tool.details = decoded.decoded_details(&tool.name);
                }
            });
        }
        Frame::ToolExecutionEnd {
            tool_call_id,
            result,
            is_error,
        } => {
            let decoded = decode::<ToolOutput>(&result);
            let output = decoded
                .as_ref()
                .map(ToolOutput::text)
                .unwrap_or_else(|| tool_result_text(&result));
            app.update_tool(&tool_call_id, |tool| {
                tool.output = output;
                tool.partial = false;
                tool.status = ToolStatus::from_error(is_error);
                tool.error = is_error;
                tool.ended_at_ms = Some(now_ms);
                if let Some(decoded) = &decoded {
                    tool.details = decoded.decoded_details(&tool.name);
                }
            });
        }
        Frame::TurnEnd { error } => {
            if let Some(error) = error {
                app.push_entry(Entry::notice(format!("Error: {error}")));
            }
        }
        Frame::SessionInfoChanged { name } => {
            app.session_name = name;
            app.dirty = true;
        }
        Frame::ThinkingLevelChanged { level } => {
            app.thinking = level;
            app.dirty = true;
        }
        Frame::CompactionStart => app.set_note("Compacting context...".to_string()),
        Frame::CompactionEnd => {
            app.note = None;
            app.needs_stats_refresh = true;
            app.dirty = true;
        }
        Frame::AutoRetryStart { error_message } => {
            app.set_note(error_message.unwrap_or_else(|| "Retrying...".to_string()));
        }
        Frame::AutoRetryEnd => {
            app.note = None;
            app.dirty = true;
        }
        Frame::Other => {}
    }
}

/// The tool calls a message announces become tool entries, so the card is
/// on screen while the call is still pending. The call id is the identity:
/// the announcement and the execution events share it.
fn ensure_pending_tools(app: &mut App, message: &AgentMessage) {
    for tool in pending_tools(message) {
        app.ensure_tool(tool);
    }
}

fn apply_message_start(app: &mut App, message: &AgentMessage, now_ms: u64) {
    match message.role.as_str() {
        "assistant" => app.push_entry(Entry::assistant_at(message, true, Some(now_ms), None)),
        "user" => app.push_entry(Entry::user(message.text())),
        _ => {}
    }
}

fn apply_response(
    app: &mut App,
    command: &str,
    success: bool,
    data: &Value,
    error: Option<&str>,
    now_ms: u64,
) {
    if !success {
        app.set_note(error.unwrap_or("request failed").to_string());
        return;
    }
    match command {
        "get_state" => {
            if let Some(state) = decode::<SessionState>(data) {
                apply_state(app, state);
            }
        }
        "get_messages" => {
            if let Some(messages) = decode::<MessagesData>(data) {
                app.entries = messages
                    .messages
                    .iter()
                    .flat_map(entries_of_message)
                    .collect();
                app.tool_collapsed.clear();
                if let Some(notice) = app.pending_notice.take() {
                    app.entries.push(Entry::Notice(notice));
                }
                app.dirty = true;
            }
        }
        "get_session_stats" => {
            if let Some(stats) = decode::<SessionStats>(data) {
                apply_stats(app, stats);
                app.stats_updated_at_ms = Some(now_ms);
            }
        }
        "get_commands" => {
            if let Some(commands) = decode::<CommandsData>(data) {
                app.commands = commands.commands;
                refresh_completion(app);
            }
        }
        "get_available_models" => {
            app.models = decode::<ModelsData>(data)
                .map(|models| models.models.iter().map(ModelChoice::from).collect())
                .unwrap_or_default();
            if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
                picker.loading = false;
            }
            app.settle_picker_selection();
            app.note = None;
            app.dirty = true;
        }
        "set_model" => {
            app.overlay = None;
            app.note = None;
            if let Some(model) = decode::<ModelInfo>(data) {
                apply_model(app, &model);
                if let Some(choice) = app.current_model() {
                    if let Some(level) = clamped_level(&choice.thinking_levels, &app.thinking) {
                        app.thinking = level;
                    }
                }
            }
            app.dirty = true;
        }
        "cycle_thinking_level" => {
            if let Some(level) = data.get("level").and_then(Value::as_str) {
                app.thinking = level.to_string();
            }
            app.note = None;
            app.dirty = true;
        }
        "new_session" => {
            app.entries.clear();
            app.tool_collapsed.clear();
            app.session_id.clear();
            app.session_name = None;
            app.note = None;
            app.completion = None;
            app.dirty = true;
        }
        _ => {
            app.note = None;
            app.dirty = true;
        }
    }
}

fn apply_state(app: &mut App, state: SessionState) {
    if let Some(model) = state.model.as_ref() {
        apply_model(app, model);
    }
    if let Some(thinking) = state.thinking_level {
        app.thinking = thinking;
    }
    if let Some(streaming) = state.is_streaming {
        app.streaming = streaming;
    }
    if let Some(session_id) = state.session_id {
        app.session_id = session_id;
    }
    if let Some(auto_compaction) = state.auto_compaction_enabled {
        app.auto_compaction = auto_compaction;
    }
    app.session_name = state.session_name;
    if let Some(actions) = state.session_actions {
        app.queued = actions.queued_count;
    }
    app.dirty = true;
}

fn apply_model(app: &mut App, model: &ModelInfo) {
    app.model_id = model.id.clone();
    app.model = model.name.clone().unwrap_or_else(|| model.id.clone());
    app.provider = model.provider.clone();
}

fn apply_stats(app: &mut App, stats: SessionStats) {
    app.session_file = stats.session_file;
    app.cost = stats.cost;
    if let Some(tokens) = stats.tokens {
        app.input_tokens = tokens.input;
        app.output_tokens = tokens.output;
        app.cache_read = tokens.cache_read;
        app.cache_write = tokens.cache_write;
        app.total_tokens = tokens.total;
    }
    if let Some(context) = stats.context_usage {
        app.context_tokens = context.tokens;
        app.context_window = context.context_window;
    }
    app.user_messages = stats.user_messages;
    app.assistant_messages = stats.assistant_messages;
    app.tool_calls = stats.tool_calls;
    app.tool_results = stats.tool_results;
    app.dirty = true;
}

fn entries_of_message(message: &AgentMessage) -> Vec<Entry> {
    match message.role.as_str() {
        "user" => vec![Entry::user(message.text())],
        "assistant" => vec![Entry::assistant(message, false)],
        "toolResult" => {
            let is_error = message.is_error.unwrap_or(false);
            let mut tool = Tool::new(
                message.tool_call_id.clone().unwrap_or_default(),
                message
                    .tool_name
                    .clone()
                    .unwrap_or_else(|| "tool".to_string()),
                Value::Null,
            );
            tool.status = ToolStatus::from_error(is_error);
            tool.error = is_error;
            tool.output = message.text();
            vec![Entry::tool(tool)]
        }
        _ => Vec::new(),
    }
}

fn tool_result_text(result: &Value) -> String {
    decode::<ToolOutput>(result)
        .map(|output| output.text())
        .or_else(|| result.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// What the paste fold needs beyond the app's own state: raw bytes to write
/// back to the terminal, or a status line for the composer's note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteAction {
    /// The packet is absorbed; nothing to send back.
    None,
    /// An OSC 5522 read request to write to the terminal verbatim.
    Write(String),
    /// A message for the note line.
    Note(String),
}

/// Folds one OSC 5522 paste-event body (the raw bytes after `5522;`) into
/// the draft and its attachments. The one place that talks to the paste
/// controller: mime choice, image dimensions and the collapse thresholds
/// are decided here once, against [`crate::paste`]'s tables.
pub fn apply_paste(app: &mut App, controller: &mut PasteController, bytes: &[u8]) -> PasteAction {
    match controller.feed(bytes) {
        Transition::Ignored => PasteAction::None,
        Transition::Failed(_) => PasteAction::Note("clipboard paste failed".to_string()),
        Transition::Offered { password, mimes } => match paste::choose_mime(&mimes) {
            Some(mime) => {
                if mime.starts_with("image/") {
                    // The chip mounts before the bytes arrive; the read
                    // fills it in at DONE.
                    app.attachments.push(Attachment::Image {
                        data: String::new(),
                        mime: mime.clone(),
                        width: None,
                        height: None,
                        progress: Some(0.0),
                        blob: None,
                    });
                    app.dirty = true;
                }
                PasteAction::Write(paste::read_request(&password, &mime, "Paste event"))
            }
            None => PasteAction::Note("no supported clipboard type".to_string()),
        },
        // Chunks only advance the read; the payload lands at DONE.
        Transition::Chunk { .. } => PasteAction::None,
        Transition::Done { mime, bytes } => {
            if bytes.is_empty() {
                drop_inflight_image(app);
                return PasteAction::Note("clipboard paste was empty".to_string());
            }
            if mime.starts_with("image/") {
                let dims = paste::decode_image_dim(&bytes, &mime);
                let data = paste::b64_encode(&bytes);
                match app
                    .attachments
                    .iter_mut()
                    .rev()
                    .find(|attachment| in_flight_image(attachment, &mime))
                {
                    Some(Attachment::Image {
                        data: slot,
                        width: slot_w,
                        height: slot_h,
                        progress,
                        ..
                    }) => {
                        *slot = data;
                        *slot_w = dims.map(|(width, _)| width);
                        *slot_h = dims.map(|(_, height)| height);
                        *progress = None;
                    }
                    _ => app.attachments.push(Attachment::Image {
                        data,
                        mime,
                        width: dims.map(|(width, _)| width),
                        height: dims.map(|(_, height)| height),
                        progress: None,
                        blob: None,
                    }),
                }
                app.dirty = true;
                PasteAction::None
            } else {
                match String::from_utf8(bytes) {
                    Ok(text) => {
                        if paste::should_collapse_text(&text) {
                            app.attachments.push(Attachment::TextChip { text });
                        } else {
                            app.draft.insert(&text);
                            refresh_completion(app);
                        }
                        app.dirty = true;
                        PasteAction::None
                    }
                    Err(_) => PasteAction::Note("clipboard paste was not valid text".to_string()),
                }
            }
        }
    }
}

/// The chip this read opened: an image of the same mime still waiting for
/// its bytes.
fn in_flight_image(attachment: &Attachment, mime: &str) -> bool {
    matches!(
        attachment,
        Attachment::Image {
            data,
            mime: slot_mime,
            progress: Some(_),
            blob: None,
            ..
        } if data.is_empty() && slot_mime == mime
    )
}

fn drop_inflight_image(app: &mut App) {
    if let Some(index) = app.attachments.iter().rposition(|attachment| {
        matches!(
            attachment,
            Attachment::Image {
                progress: Some(_),
                blob: None,
                ..
            }
        )
    }) {
        app.attachments.remove(index);
        app.dirty = true;
    }
}

pub fn handle_key(rpc: &mut Rpc, app: &mut App, key: &Key) {
    if app.overlay.is_some() {
        handle_overlay_key(rpc, app, key);
        return;
    }
    if key.alt && key.name == "p" {
        open_models(rpc, app);
        return;
    }
    if key.shift && key.name == "tab" {
        send_simple(rpc, app, "cycle_thinking_level");
        return;
    }
    if app.completion.is_some() {
        match key.name.as_str() {
            "up" => {
                if let Some(completion) = app.completion.as_mut() {
                    completion.move_selection(-1);
                }
                app.dirty = true;
                return;
            }
            "down" => {
                if let Some(completion) = app.completion.as_mut() {
                    completion.move_selection(1);
                }
                app.dirty = true;
                return;
            }
            "tab" | "enter" => {
                accept_completion(app);
                return;
            }
            "escape" => {
                app.completion = None;
                app.dirty = true;
                return;
            }
            _ => {}
        }
    }
    if key.name == "paste" {
        if let Some(text) = key.text.as_deref() {
            app.draft.insert(text);
            refresh_completion(app);
            app.dirty = true;
        }
        return;
    }
    if !key.ctrl && !key.alt && !key.meta {
        if let Some(text) = key.typed() {
            app.draft.insert(text);
            refresh_completion(app);
            app.dirty = true;
            return;
        }
    }
    match key.name.as_str() {
        "enter" if key.shift || key.alt => app.draft.insert("\n"),
        "enter" => {
            submit(rpc, app);
            return;
        }
        "backspace" => app.draft.backspace(),
        "delete" => app.draft.delete(),
        "left" => app.draft.move_by(-1),
        "right" => app.draft.move_by(1),
        "home" => app.draft.move_to_line(true),
        "end" => app.draft.move_to_line(false),
        "up" => {
            navigate_history(app, true);
            return;
        }
        "down" => {
            navigate_history(app, false);
            return;
        }
        "escape" => app.draft.clear(),
        "tab" => {}
        _ if key.ctrl => handle_ctrl(rpc, app, &key.name),
        _ => return,
    }
    refresh_completion(app);
    app.dirty = true;
}

pub fn apply_native_edit(app: &mut App, edit: &Edit) {
    app.draft
        .apply_native_edit(edit.from, edit.to, &edit.text, edit.cursor, edit.len);
    refresh_completion(app);
    app.dirty = true;
}

pub fn undo_draft(app: &mut App) {
    app.draft.undo();
    refresh_completion(app);
    app.dirty = true;
}

pub fn refresh_completion(app: &mut App) {
    if app.overlay.is_some() {
        app.completion = None;
        return;
    }
    let previous = app
        .completion
        .as_ref()
        .and_then(|state| state.selected_item().map(|item| item.value.clone()));
    let next = autocomplete::suggestions(
        app.draft.text(),
        app.draft.cursor(),
        &app.commands,
        &app.files,
    )
    .map(|mut state| {
        if let Some(previous) = previous {
            if let Some(index) = state.items.iter().position(|item| item.value == previous) {
                state.selected = index;
            }
        }
        state
    });
    if next != app.completion {
        app.completion = next;
        app.dirty = true;
    }
}

fn accept_completion(app: &mut App) {
    let Some(completion) = app.completion.clone() else {
        return;
    };
    let Some(item) = completion.selected_item().cloned() else {
        return;
    };
    let cursor = completion.start + item.insert.chars().count();
    app.draft
        .replace_chars(completion.start, completion.end, &item.insert, cursor);
    app.completion = None;
    refresh_completion(app);
    app.dirty = true;
}

fn item_index(item_id: &str) -> Option<usize> {
    item_id
        .rsplit_once("item-")
        .and_then(|(_, index)| index.parse().ok())
}

fn handle_ctrl(rpc: &mut Rpc, app: &mut App, name: &str) {
    match name {
        "c" => {
            if app.streaming {
                send_simple(rpc, app, "abort");
                app.set_note("aborting".to_string());
            } else {
                app.quit = true;
            }
        }
        "d" => app.quit = app.draft.is_empty(),
        "u" => app.draft.drop_before_cursor(),
        "w" => app.draft.delete_word(),
        "j" => app.draft.insert("\n"),
        "l" => app.dirty = true,
        _ => {}
    }
}

fn handle_overlay_key(rpc: &mut Rpc, app: &mut App, key: &Key) {
    if matches!(app.overlay, Some(Overlay::Model(_))) {
        handle_model_picker_key(rpc, app, key);
        return;
    }
    if key.name == "escape" || (key.ctrl && key.name == "c") {
        app.overlay = None;
        app.dirty = true;
        return;
    }
    if key.name == "r" && matches!(app.overlay, Some(Overlay::Usage)) {
        send_simple(rpc, app, "get_session_stats");
    }
}

fn clear_picker_query(app: &mut App) {
    if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
        picker.query.clear();
    }
    app.settle_picker_selection();
    app.dirty = true;
}

fn cycle_picker_scope(app: &mut App, delta: isize) {
    let mut scopes = vec!["all".to_string()];
    scopes.extend(
        app.provider_scopes()
            .into_iter()
            .map(|(_, provider, _)| format!("provider:{provider}")),
    );
    let Some(Overlay::Model(picker)) = app.overlay.as_ref() else {
        return;
    };
    let current = scopes
        .iter()
        .position(|scope| *scope == picker.scope)
        .unwrap_or(0) as isize;
    let next = scopes[(current + delta).rem_euclid(scopes.len() as isize) as usize].clone();
    if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
        picker.scope = next;
        picker.pending_level = None;
    }
    app.settle_picker_selection();
    app.dirty = true;
}

fn handle_model_picker_key(rpc: &mut Rpc, app: &mut App, key: &Key) {
    if key.ctrl && key.name == "c" {
        app.overlay = None;
        app.dirty = true;
        return;
    }
    match key.name.as_str() {
        "escape" => {
            let has_query = matches!(app.overlay.as_ref(), Some(Overlay::Model(picker)) if !picker.query.is_empty());
            if has_query {
                clear_picker_query(app);
            } else {
                app.overlay = None;
                app.dirty = true;
            }
            return;
        }
        "up" => {
            app.move_picker_selection(-1);
            return;
        }
        "down" => {
            app.move_picker_selection(1);
            return;
        }
        "enter" => {
            if let Some(Overlay::Model(picker)) = app.overlay.as_ref() {
                if let Some(selected) = picker.selected.clone() {
                    pick_model_by_selector(rpc, app, &selected);
                }
            }
            return;
        }
        "tab" => {
            cycle_picker_scope(app, if key.shift { -1 } else { 1 });
            return;
        }
        "left" => {
            app.step_picker_level(-1);
            return;
        }
        "right" => {
            app.step_picker_level(1);
            return;
        }
        "backspace" => {
            if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
                picker.query.pop();
            }
            app.settle_picker_selection();
            app.dirty = true;
            return;
        }
        _ => {}
    }
    if key.name == "paste" {
        if let (Some(text), Some(Overlay::Model(picker))) =
            (key.text.as_deref(), app.overlay.as_mut())
        {
            picker.query.push_str(text);
        }
        app.settle_picker_selection();
        app.dirty = true;
        return;
    }
    if key.ctrl && key.name == "u" {
        clear_picker_query(app);
        return;
    }
    if !key.ctrl && !key.alt && !key.meta {
        if let Some(text) = key.typed() {
            if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
                picker.query.push_str(text);
            }
            app.settle_picker_selection();
            app.dirty = true;
        }
    }
}

pub fn handle_msg(rpc: &mut Rpc, app: &mut App, msg: Msg) {
    match msg {
        Msg::Focus => {}
        Msg::Submit => submit(rpc, app),
        Msg::Stop => stop_turn(rpc, app),
        Msg::OpenModel => open_models(rpc, app),
        Msg::OpenUsage => open_usage(rpc, app),
        Msg::OpenContext => open_context(rpc, app),
        Msg::CloseOverlay => {
            app.overlay = None;
            app.dirty = true;
        }
        Msg::CycleThinking => send_simple(rpc, app, "cycle_thinking_level"),
        Msg::RefreshStats => send_simple(rpc, app, "get_session_stats"),
        Msg::PickerSelect(item) => select_picker_model(app, &item),
        Msg::PickerActivate(item) => pick_model_by_selector(rpc, app, &item),
        Msg::PickerScope(scope) => set_picker_scope(app, &scope),
        Msg::PickerLevel(level) => set_picker_level(app, &level),
        Msg::ClearPickerQuery => clear_picker_query(app),
        Msg::SelectItem(item) => select_item(app, &item),
        Msg::ActivateItem(item) => activate_item(app, &item),
        Msg::ToggleTool { id, collapsed } => app.set_tool_collapsed(&id, collapsed),
    }
}

fn stop_turn(rpc: &mut Rpc, app: &mut App) {
    send(rpc, app, "abort", Map::new());
    app.note = Some("stopping".to_string());
    app.dirty = true;
}

fn open_models(rpc: &mut Rpc, app: &mut App) {
    app.completion = None;
    let loading = app.models.is_empty();
    app.overlay = Some(Overlay::Model(ModelPickerState::new(
        app.current_selector(),
        loading,
    )));
    app.settle_picker_selection();
    send(rpc, app, "get_available_models", Map::new());
    app.note = None;
    app.dirty = true;
}

fn open_usage(rpc: &mut Rpc, app: &mut App) {
    app.completion = None;
    app.overlay = Some(Overlay::Usage);
    send(rpc, app, "get_session_stats", Map::new());
    app.dirty = true;
}

fn open_context(rpc: &mut Rpc, app: &mut App) {
    app.completion = None;
    app.overlay = Some(Overlay::Context);
    send(rpc, app, "get_session_stats", Map::new());
    app.dirty = true;
}

/// Asks the backend for the session stats once a batch folded a finished
/// message or compaction.
pub fn refresh_stats_if_needed(rpc: &mut Rpc, app: &mut App) {
    if app.needs_stats_refresh {
        app.needs_stats_refresh = false;
        send_simple(rpc, app, "get_session_stats");
    }
}

fn select_picker_model(app: &mut App, item: &str) {
    if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
        if picker.selected.as_deref() != Some(item) {
            picker.selected = Some(item.to_string());
            picker.pending_level = None;
        }
        app.dirty = true;
    }
}

fn set_picker_scope(app: &mut App, scope: &str) {
    let valid = scope == "all"
        || app
            .provider_scopes()
            .iter()
            .any(|(_, provider, _)| format!("provider:{provider}") == scope);
    if !valid {
        return;
    }
    if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
        picker.scope = scope.to_string();
        picker.pending_level = None;
    }
    app.settle_picker_selection();
    app.dirty = true;
}

fn set_picker_level(app: &mut App, level: &str) {
    let supported = matches!(
        app.overlay.as_ref(),
        Some(Overlay::Model(picker))
            if picker
                .selected
                .as_deref()
                .and_then(|selector| app.model_by_selector(selector))
                .is_some_and(|model| model.thinking_levels.iter().any(|offered| offered == level))
    );
    if !supported {
        return;
    }
    if let Some(Overlay::Model(picker)) = app.overlay.as_mut() {
        picker.pending_level = Some(level.to_string());
        app.dirty = true;
    }
}

fn select_item(app: &mut App, item: &str) {
    let Some(index) = item_index(item) else {
        return;
    };
    if let Some(completion) = app.completion.as_mut() {
        if index < completion.items.len() {
            completion.selected = index;
            app.dirty = true;
        }
    }
}

fn activate_item(app: &mut App, item: &str) {
    let Some(index) = item_index(item) else {
        return;
    };
    if app.completion.is_some() {
        if let Some(completion) = app.completion.as_mut() {
            completion.selected = index.min(completion.items.len().saturating_sub(1));
        }
        accept_completion(app);
    }
}

fn pick_model_by_selector(rpc: &mut Rpc, app: &mut App, selector: &str) {
    let Some(choice) = app.model_by_selector(selector).cloned() else {
        return;
    };
    let pending = match app.overlay.as_ref() {
        Some(Overlay::Model(picker)) => picker.pending_level.clone(),
        _ => None,
    };
    send(
        rpc,
        app,
        "set_model",
        string_fields(&[("provider", &choice.provider), ("modelId", &choice.id)]),
    );
    let had_pending = pending.is_some();
    let level = pending.or_else(|| clamped_level(&choice.thinking_levels, &app.thinking));
    app.model = choice.name;
    app.model_id = choice.id;
    app.provider = choice.provider;
    app.overlay = None;
    app.note = None;
    if let Some(level) = level {
        let changed = level != app.thinking;
        app.thinking = level.clone();
        if changed || had_pending {
            send(
                rpc,
                app,
                "set_thinking_level",
                string_fields(&[("level", &level)]),
            );
        }
    }
    app.dirty = true;
}

fn submit(rpc: &mut Rpc, app: &mut App) {
    let text = app.draft.text().to_string();
    submit_text(rpc, app, text);
}

pub fn submit_text(rpc: &mut Rpc, app: &mut App, text: String) {
    if text.trim().is_empty() {
        return;
    }
    app.completion = None;
    app.draft.clear();
    app.history.insert(0, text.clone());
    app.history_pos = 0;
    app.dirty = true;
    match text.strip_prefix('/') {
        Some(command) => handle_slash(rpc, app, command),
        None => send_prompt(rpc, app, &text),
    }
}

fn handle_slash(rpc: &mut Rpc, app: &mut App, command: &str) {
    let name = command.split_whitespace().next().unwrap_or("");
    match name {
        "model" => open_models(rpc, app),
        "context" => open_context(rpc, app),
        "usage" => open_usage(rpc, app),
        "help" => {
            app.overlay = Some(Overlay::Help);
            app.completion = None;
            app.dirty = true;
        }
        "clear" => {
            app.entries.clear();
            app.tool_collapsed.clear();
            app.dirty = true;
        }
        "new" => send_simple(rpc, app, "new_session"),
        "compact" => send_simple(rpc, app, "compact"),
        "quit" | "exit" => app.quit = true,
        _ => send_prompt(rpc, app, &format!("/{command}")),
    }
}

fn send_prompt(rpc: &mut Rpc, app: &mut App, text: &str) {
    // The message carries omp's vision markers for the attached images;
    // the images themselves ride as message content entries in the same
    // order the markers number them.
    let mut message = text.trim().to_string();
    let markers = app.vision_markers();
    if !markers.is_empty() {
        message.push(' ');
        message.push_str(&markers);
    }
    let mut command = PromptCommand::new(message);
    for attachment in &app.attachments {
        if let Attachment::Image { data, mime, .. } = attachment {
            // An image still reading its bytes has nothing to send.
            if !data.is_empty() {
                command = command.with_image(data.clone(), mime.clone());
            }
        }
    }
    if app.streaming {
        command = command.with_streaming_behavior(StreamingBehavior::Steer);
    }
    let mut payload = serde_json::to_value(&command)
        .ok()
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    // `Rpc::send` stamps the frame's `type` and `id` itself.
    payload.remove("type");
    send(rpc, app, "prompt", payload);
    app.attachments.clear();
    app.dirty = true;
}

fn navigate_history(app: &mut App, previous: bool) {
    if app.history.is_empty() {
        return;
    }
    let next = if previous {
        (app.history_pos + 1).min(app.history.len())
    } else {
        app.history_pos.saturating_sub(1)
    };
    if next == app.history_pos {
        return;
    }
    app.history_pos = next;
    let text = match app.history.get(next.saturating_sub(1)) {
        Some(text) if next > 0 => text.clone(),
        _ => String::new(),
    };
    app.draft.replace(text);
    app.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_end_decodes_details_once() {
        let start = Frame::parse(
            r#"{"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"ls"}}"#,
        )
        .unwrap();
        let mut app = App::new(".".to_string());
        apply_frame(&mut app, start, 500);
        let frame = Frame::parse(
      r#"{"type":"tool_execution_end","toolCallId":"t1","result":{"content":[{"type":"text","text":"out"}],"details":{"command":"ls","exitCode":2}},"isError":true}"#,
        )
        .unwrap();
        apply_frame(&mut app, frame, 1_000);
        match app.entries.as_slice() {
            [Entry::Tool(tool)] => {
                assert!(tool.error);
                assert_eq!(tool.output, "out");
                assert_eq!(tool.ended_at_ms, Some(1_000));
                assert_eq!(
                    tool.details,
                    crate::protocol::ToolDetails::Bash(crate::protocol::BashDetails {
                        command: "ls".to_string(),
                        output: String::new(),
                        exit_code: Some(2),
                        cancelled: false,
                        truncated: false,
                    })
                );
            }
            _ => panic!("expected one tool entry"),
        }
    }

    #[test]
    fn a_real_turn_renders_the_reply_and_the_tool_card() {
        let mut app = App::new(".".to_string());
        for line in [
            r#"{"type":"message_start","message":{"role":"user","content":"hello","timestamp":1}}"#,
            r#"{"type":"message_start","message":{"role":"assistant","content":[{"type":"thinking","thinking":"thinking now"},{"type":"text","text":"Hello from Eukhe"},{"type":"toolCall","id":"call-1","name":"bash","arguments":{"script":"echo hi"}}],"api":"faux","provider":"faux","model":"faux-1","stopReason":"toolUse","timestamp":2}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"thinking","thinking":"thinking now"},{"type":"text","text":"Hello from Eukhe"},{"type":"toolCall","id":"call-1","name":"bash","arguments":{"script":"echo hi"}}],"api":"faux","provider":"faux","model":"faux-1","stopReason":"toolUse","timestamp":2}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"call-1","toolName":"bash","result":{"content":[{"type":"text","text":"hi"}]},"isError":false}"#,
        ] {
            let frame = Frame::parse(line).unwrap();
            apply_frame(&mut app, frame, 100);
        }
        assert_eq!(app.entries.len(), 3, "{:?}", app.entries);
        let names: Vec<&str> = app
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Tool(tool) => Some(tool.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["bash"]);
        let reply = app.entries.iter().find_map(|entry| match entry {
            Entry::Assistant { blocks, .. } => Some(blocks.clone()),
            _ => None,
        });
        assert!(reply.is_some(), "the assistant reply is missing");
    }
}
