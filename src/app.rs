use serde_json::{Map, Value};
use tern_sdk::wire::Edit;
use tern_sdk::Key;

use crate::autocomplete;
use crate::model::{blocks_of, App, Entry, ModelChoice, Msg, Overlay, Tool, ToolStatus};
use crate::protocol::{
    decode, AgentMessage, CommandsData, Frame, MessagesData, ModelInfo, ModelsData, SessionState,
    SessionStats, ToolOutput,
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

pub fn apply_frame(app: &mut App, frame: Frame) {
    match frame {
        Frame::Response {
            command,
            success,
            data,
            error,
        } => apply_response(app, &command, success, &data, error.as_deref()),
        Frame::AgentStart => {
            app.streaming = true;
            app.dirty = true;
        }
        Frame::AgentEnd => {
            app.streaming = false;
            app.dirty = true;
        }
        Frame::MessageStart { message } => apply_message_start(app, &message),
        Frame::MessageUpdate { message } => {
            app.replace_streaming(blocks_of(&message), message.error_message.clone(), None);
        }
        Frame::MessageEnd { message } => {
            app.streaming = false;
            if message.role == "assistant" {
                app.replace_streaming(
                    blocks_of(&message),
                    message.error_message.clone(),
                    Some(message.aborted()),
                );
            }
            app.dirty = true;
        }
        Frame::ToolExecutionStart {
            tool_call_id,
            tool_name,
            args,
        } => {
            app.push_entry(Entry::tool(Tool {
                id: tool_call_id,
                name: tool_name,
                args: summarize_args(&args),
                status: ToolStatus::Running,
                output: String::new(),
                error: false,
            }));
            app.dirty = true;
        }
        Frame::ToolExecutionUpdate {
            tool_call_id,
            partial_result,
        } => {
            let output = tool_result_text(&partial_result);
            if !output.is_empty() {
                app.update_tool(&tool_call_id, |tool| tool.output = output);
            }
        }
        Frame::ToolExecutionEnd {
            tool_call_id,
            result,
            is_error,
        } => {
            let output = tool_result_text(&result);
            app.update_tool(&tool_call_id, |tool| {
                tool.output = output;
                tool.status = ToolStatus::from_error(is_error);
                tool.error = is_error;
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

fn apply_message_start(app: &mut App, message: &AgentMessage) {
    match message.role.as_str() {
        "assistant" => app.push_entry(Entry::assistant(message, true)),
        "user" => app.push_entry(Entry::user(message.text())),
        _ => {}
    }
}

fn apply_response(app: &mut App, command: &str, success: bool, data: &Value, error: Option<&str>) {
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
                app.dirty = true;
            }
        }
        "get_session_stats" => {
            if let Some(stats) = decode::<SessionStats>(data) {
                apply_stats(app, stats);
            }
        }
        "get_commands" => {
            if let Some(commands) = decode::<CommandsData>(data) {
                app.commands = commands.commands;
                refresh_completion(app);
            }
        }
        "get_available_models" => {
            let models: Vec<ModelChoice> = decode::<ModelsData>(data)
                .map(|models| models.models.iter().map(ModelChoice::from).collect())
                .unwrap_or_default();
            app.models = models.clone();
            app.overlay = Some(Overlay::Model {
                models,
                selected: 0,
            });
            app.note = None;
            app.dirty = true;
        }
        "set_model" => {
            app.overlay = None;
            app.note = None;
            if let Some(model) = decode::<ModelInfo>(data) {
                apply_model(app, &model);
            }
            app.dirty = true;
        }
        "new_session" => {
            app.entries.clear();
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
    app.session_name = state.session_name;
    if let Some(actions) = state.session_actions {
        app.queued = actions.queued_count;
    }
    app.dirty = true;
}

fn apply_model(app: &mut App, model: &ModelInfo) {
    app.model = model.name.clone().unwrap_or_else(|| model.id.clone());
    app.provider = model.provider.clone();
}

fn apply_stats(app: &mut App, stats: SessionStats) {
    app.cost = stats.cost;
    if let Some(tokens) = stats.tokens {
        app.input_tokens = tokens.input;
        app.output_tokens = tokens.output;
    }
    if let Some(context) = stats.context_usage {
        app.context_tokens = context.tokens;
        app.context_window = context.context_window;
    }
    app.dirty = true;
}

fn entries_of_message(message: &AgentMessage) -> Vec<Entry> {
    match message.role.as_str() {
        "user" => vec![Entry::user(message.text())],
        "assistant" => vec![Entry::assistant(message, false)],
        "toolResult" => vec![Entry::tool(Tool {
            id: message.tool_call_id.clone().unwrap_or_default(),
            name: message
                .tool_name
                .clone()
                .unwrap_or_else(|| "tool".to_string()),
            args: String::new(),
            status: ToolStatus::from_error(message.is_error.unwrap_or(false)),
            output: message.text(),
            error: message.is_error.unwrap_or(false),
        })],
        _ => Vec::new(),
    }
}

fn summarize_args(args: &Value) -> String {
    let direct = ["command", "path", "file_path", "pattern", "query"]
        .iter()
        .find_map(|key| args.get(*key).and_then(Value::as_str));
    match direct {
        Some(value) => truncate(value, 100),
        None => truncate(&serde_json::to_string(args).unwrap_or_default(), 80),
    }
}

fn truncate(text: &str, limit: usize) -> String {
    text.chars()
        .take(limit)
        .collect::<String>()
        .replace('\n', " ")
}

fn tool_result_text(result: &Value) -> String {
    decode::<ToolOutput>(result)
        .map(|output| output.text())
        .or_else(|| result.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn handle_key(rpc: &mut Rpc, app: &mut App, key: &Key) {
    if app.overlay.is_some() {
        handle_overlay_key(rpc, app, key);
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
    if key.name == "escape" || (key.ctrl && key.name == "c") {
        app.overlay = None;
        app.dirty = true;
        return;
    }
    let Some(Overlay::Model { models, selected }) = app.overlay.as_mut() else {
        return;
    };
    match key.name.as_str() {
        "up" => *selected = selected.saturating_sub(1),
        "down" => *selected = (*selected + 1).min(models.len().saturating_sub(1)),
        "enter" => {
            let index = *selected;
            pick_model(rpc, app, index);
            return;
        }
        _ => return,
    }
    app.dirty = true;
}

pub fn handle_msg(rpc: &mut Rpc, app: &mut App, msg: Msg) {
    match msg {
        Msg::Focus => {}
        Msg::Submit => submit(rpc, app),
        Msg::Stop => stop_turn(rpc, app),
        Msg::OpenModel => open_models(rpc, app),
        Msg::SelectItem(item) => select_item(app, &item),
        Msg::ActivateItem(item) => activate_item(rpc, app, &item),
    }
}

fn stop_turn(rpc: &mut Rpc, app: &mut App) {
    send(rpc, app, "abort", Map::new());
    app.note = Some("stopping".to_string());
    app.dirty = true;
}

fn open_models(rpc: &mut Rpc, app: &mut App) {
    app.completion = None;
    send(rpc, app, "get_available_models", Map::new());
    app.note = Some("loading models".to_string());
    app.dirty = true;
}

fn select_item(app: &mut App, item: &str) {
    let Some(index) = item_index(item) else {
        return;
    };
    if let Some(Overlay::Model { selected, .. }) = app.overlay.as_mut() {
        *selected = index;
        app.dirty = true;
        return;
    }
    if let Some(completion) = app.completion.as_mut() {
        if index < completion.items.len() {
            completion.selected = index;
            app.dirty = true;
        }
    }
}

fn activate_item(rpc: &mut Rpc, app: &mut App, item: &str) {
    let Some(index) = item_index(item) else {
        return;
    };
    if matches!(app.overlay, Some(Overlay::Model { .. })) {
        pick_model(rpc, app, index);
        return;
    }
    if app.completion.is_some() {
        if let Some(completion) = app.completion.as_mut() {
            completion.selected = index.min(completion.items.len().saturating_sub(1));
        }
        accept_completion(app);
    }
}

fn pick_model(rpc: &mut Rpc, app: &mut App, index: usize) {
    let Some(choice) = app.models.get(index).cloned() else {
        return;
    };
    send(
        rpc,
        app,
        "set_model",
        string_fields(&[("provider", &choice.provider), ("modelId", &choice.id)]),
    );
    app.model = choice.name;
    app.provider = choice.provider;
    app.overlay = None;
    app.note = None;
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
        "model" => {
            app.overlay = Some(Overlay::Model {
                models: app.models.clone(),
                selected: 0,
            });
            app.completion = None;
            send_simple(rpc, app, "get_available_models");
            app.dirty = true;
        }
        "context" => {
            app.overlay = Some(Overlay::Context);
            app.completion = None;
            app.dirty = true;
        }
        "help" => {
            app.overlay = Some(Overlay::Help);
            app.completion = None;
            app.dirty = true;
        }
        "clear" => {
            app.entries.clear();
            app.dirty = true;
        }
        "new" => send_simple(rpc, app, "new_session"),
        "compact" => send_simple(rpc, app, "compact"),
        "quit" | "exit" => app.quit = true,
        _ => send_prompt(rpc, app, &format!("/{command}")),
    }
}

fn send_prompt(rpc: &mut Rpc, app: &mut App, text: &str) {
    let mut payload = string_fields(&[("message", text.trim())]);
    if app.streaming {
        payload.insert(
            "streamingBehavior".to_string(),
            Value::String("steer".to_string()),
        );
    }
    send(rpc, app, "prompt", payload);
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
    fn summarize_args_prefers_primary_field() {
        let args = serde_json::json!({ "command": "ls -la", "path": "ignored" });
        assert_eq!(summarize_args(&args), "ls -la");
    }

    #[test]
    fn tool_result_decodes_blocks() {
        let result = serde_json::json!({
          "content": [{ "type": "text", "text": "done" }]
        });
        assert_eq!(tool_result_text(&result), "done");
    }
}
