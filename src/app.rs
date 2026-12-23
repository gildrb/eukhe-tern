use serde_json::{Map, Value};
use tern_sdk::ui::{
    self, Gap, IconAction, MessageSide, MessageVariant, Node, OverlaySize, Reveal, RuleVariant,
    Side, Status, TargetKind, Tone, ToolPreview, View,
};
use tern_sdk::Key;

use crate::rpc::Rpc;

#[derive(Clone, Debug)]
pub enum Msg {
    Send,
    Focus,
    PickModel(usize),
}

#[derive(Clone, Debug)]
enum Block {
    Text(String),
    Thinking(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolStatus {
    Running,
    Done,
    Error,
}

#[derive(Clone, Debug)]
struct Tool {
    id: String,
    name: String,
    args: String,
    status: ToolStatus,
    output: String,
    error: bool,
}

#[derive(Clone, Debug)]
enum Entry {
    User(String),
    Assistant {
        blocks: Vec<Block>,
        streaming: bool,
        error: Option<String>,
        aborted: bool,
    },
    Tool(Tool),
    Notice(String),
}

#[derive(Clone, Debug)]
struct ModelChoice {
    provider: String,
    id: String,
    name: String,
}

#[derive(Clone, Debug)]
enum Overlay {
    Model {
        models: Vec<ModelChoice>,
        selected: usize,
    },
    Context,
    Help,
}

pub struct App {
    pub rpc: Rpc,
    entries: Vec<Entry>,
    draft: String,
    cursor: usize,
    history: Vec<String>,
    history_pos: usize,
    model: String,
    provider: String,
    thinking: String,
    streaming: bool,
    session_id: String,
    session_name: Option<String>,
    context_tokens: u64,
    context_window: u64,
    cost: f64,
    input_tokens: u64,
    output_tokens: u64,
    cwd: String,
    note: Option<String>,
    overlay: Option<Overlay>,
    quit: bool,
    dirty: bool,
    show_thinking: bool,
    queued: u64,
}

impl App {
    pub fn new(rpc: Rpc, cwd: String) -> Self {
        Self {
            rpc,
            entries: Vec::new(),
            draft: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_pos: 0,
            model: "no model".to_string(),
            provider: String::new(),
            thinking: String::new(),
            streaming: false,
            session_id: String::new(),
            session_name: None,
            context_tokens: 0,
            context_window: 0,
            cost: 0.0,
            input_tokens: 0,
            output_tokens: 0,
            cwd,
            note: None,
            overlay: None,
            quit: false,
            dirty: true,
            show_thinking: true,
            queued: 0,
        }
    }

    pub fn initial_commands(&mut self) {
        let _ = self.rpc.send_simple("get_state");
        let _ = self.rpc.send_simple("get_messages");
        let _ = self.rpc.send_simple("get_session_stats");
    }

    pub fn is_quit(&self) -> bool {
        self.quit
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn drain_events(&mut self) {
        loop {
            match self.rpc.events().try_recv() {
                Ok(value) => {
                    if value.is_null() {
                        self.quit = true;
                        self.note = Some("eukhe backend disconnected".to_string());
                        self.dirty = true;
                        break;
                    }
                    self.apply_frame(&value);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.quit = true;
                    break;
                }
            }
        }
    }

    fn apply_frame(&mut self, frame: &Value) {
        let kind = frame
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match kind {
            "response" => self.apply_response(frame),
            "agent_start" => {
                self.streaming = true;
                self.dirty = true;
            }
            "agent_end" => {
                self.streaming = false;
                self.dirty = true;
            }
            "message_start" => {
                if let Some(message) = frame.get("message") {
                    match message.get("role").and_then(Value::as_str) {
                        Some("user") => {
                            self.entries
                                .push(Entry::User(user_text(message.get("content"))));
                            self.dirty = true;
                        }
                        Some("assistant") => {
                            self.entries.push(Entry::Assistant {
                                blocks: assistant_blocks(message.get("content")),
                                streaming: true,
                                error: message
                                    .get("errorMessage")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                aborted: false,
                            });
                            self.dirty = true;
                        }
                        Some("toolResult") => self.apply_tool_result(message),
                        _ => {}
                    }
                }
            }
            "message_update" => {
                if let Some(message) = frame.get("message") {
                    if message.get("role").and_then(Value::as_str) == Some("assistant") {
                        let blocks = assistant_blocks(message.get("content"));
                        let error = message
                            .get("errorMessage")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        self.replace_streaming(blocks, error, None);
                    }
                }
            }
            "message_end" => {
                if let Some(message) = frame.get("message") {
                    match message.get("role").and_then(Value::as_str) {
                        Some("assistant") => {
                            let blocks = assistant_blocks(message.get("content"));
                            let error = message
                                .get("errorMessage")
                                .and_then(Value::as_str)
                                .map(str::to_string);
                            let aborted = message.get("stopReason").and_then(Value::as_str)
                                == Some("aborted");
                            self.replace_streaming(blocks, error, Some(aborted));
                        }
                        Some("toolResult") => self.apply_tool_result(message),
                        _ => {}
                    }
                }
            }
            "tool_execution_start" => {
                let id = str_at(frame, &["toolCallId"]);
                let name = str_at(frame, &["toolName"]);
                let args = frame.get("args").map(summarize_args).unwrap_or_default();
                self.entries.push(Entry::Tool(Tool {
                    id,
                    name,
                    args,
                    status: ToolStatus::Running,
                    output: String::new(),
                    error: false,
                }));
                self.dirty = true;
            }
            "tool_execution_update" => {
                let id = str_at(frame, &["toolCallId"]);
                if let Some(result) = frame.get("partialResult").map(summarize_result) {
                    self.update_tool(&id, |tool| tool.output = result);
                }
            }
            "tool_execution_end" => {
                let id = str_at(frame, &["toolCallId"]);
                let error = frame
                    .get("isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let output = frame
                    .get("result")
                    .map(summarize_result)
                    .unwrap_or_default();
                self.update_tool(&id, |tool| {
                    tool.output = output;
                    tool.error = error;
                    tool.status = if error {
                        ToolStatus::Error
                    } else {
                        ToolStatus::Done
                    };
                });
            }
            "turn_end" => {
                if let Some(error) = frame.get("error").and_then(Value::as_str) {
                    self.entries.push(Entry::Notice(format!("Error: {error}")));
                    self.dirty = true;
                }
            }
            "session_info_changed" => {
                self.session_name = frame
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.dirty = true;
            }
            "thinking_level_changed" => {
                if let Some(level) = frame.get("level").and_then(Value::as_str) {
                    self.thinking = level.to_string();
                }
                self.dirty = true;
            }
            "compaction_start" => {
                self.entries
                    .push(Entry::Notice("Compacting context…".to_string()));
                self.dirty = true;
            }
            "compaction_end" => self.dirty = true,
            "auto_retry_start" => {
                let error = frame
                    .get("errorMessage")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed");
                self.note = Some(format!("Retrying: {error}"));
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn apply_response(&mut self, frame: &Value) {
        let command = frame
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let success = frame
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        match command {
            "get_state" => self.apply_state(frame.get("data").unwrap_or(&Value::Null)),
            "get_messages" => self.apply_messages(frame.get("data").unwrap_or(&Value::Null)),
            "get_session_stats" => self.apply_stats(frame.get("data").unwrap_or(&Value::Null)),
            "get_available_models" => self.apply_models(frame.get("data").unwrap_or(&Value::Null)),
            "set_model" if success => {
                if let Some(model) = frame.get("data") {
                    if let Some(name) = model.get("name").and_then(Value::as_str) {
                        self.model = name.to_string();
                    }
                    if let Some(provider) = model.get("provider").and_then(Value::as_str) {
                        self.provider = provider.to_string();
                    }
                }
                self.note = Some("model updated".to_string());
                self.dirty = true;
            }
            "prompt" | "compact" | "new_session" | "set_model" if !success => {
                let error = frame
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed");
                self.note = Some(error.to_string());
                self.dirty = true;
            }
            "new_session" if success => {
                self.entries.clear();
                self.note = Some("new session".to_string());
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn apply_state(&mut self, data: &Value) {
        if let Some(model) = data.get("model") {
            if let Some(name) = model.get("name").and_then(Value::as_str) {
                self.model = name.to_string();
            }
            if let Some(provider) = model.get("provider").and_then(Value::as_str) {
                self.provider = provider.to_string();
            }
        }
        if let Some(thinking) = data.get("thinkingLevel").and_then(Value::as_str) {
            self.thinking = thinking.to_string();
        }
        if let Some(streaming) = data.get("isStreaming").and_then(Value::as_bool) {
            self.streaming = streaming;
        }
        if let Some(id) = data.get("sessionId").and_then(Value::as_str) {
            self.session_id = id.to_string();
        }
        self.session_name = data
            .get("sessionName")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.queued = data
            .get("sessionActions")
            .and_then(|actions| actions.get("queuedCount"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        self.dirty = true;
    }

    fn apply_messages(&mut self, data: &Value) {
        let messages = data
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.entries = messages.iter().flat_map(parse_message).collect();
        self.dirty = true;
    }

    fn apply_stats(&mut self, data: &Value) {
        if let Some(context) = data.get("contextUsage") {
            self.context_tokens = context.get("tokens").and_then(Value::as_u64).unwrap_or(0);
            self.context_window = context
                .get("contextWindow")
                .and_then(Value::as_u64)
                .unwrap_or(0);
        }
        self.cost = data.get("cost").and_then(Value::as_f64).unwrap_or(0.0);
        if let Some(tokens) = data.get("tokens") {
            self.input_tokens = tokens.get("input").and_then(Value::as_u64).unwrap_or(0);
            self.output_tokens = tokens.get("output").and_then(Value::as_u64).unwrap_or(0);
        }
        self.dirty = true;
    }

    fn apply_models(&mut self, data: &Value) {
        let models: Vec<ModelChoice> = data
            .get("models")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|model| {
                        let provider = model.get("provider")?.as_str()?.to_string();
                        let id = model.get("id")?.as_str()?.to_string();
                        let name = model
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_string();
                        Some(ModelChoice { provider, id, name })
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.overlay = Some(Overlay::Model {
            models,
            selected: 0,
        });
        self.note = None;
        self.dirty = true;
    }

    fn apply_tool_result(&mut self, message: &Value) {
        let id = str_at(message, &["toolCallId"]);
        let output = summarize_result(message);
        let error = message
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let status = if error {
            ToolStatus::Error
        } else {
            ToolStatus::Done
        };
        if id.is_empty() {
            self.entries.push(Entry::Tool(Tool {
                id,
                name: "tool".to_string(),
                args: String::new(),
                status,
                output,
                error,
            }));
        } else {
            self.update_tool(&id, |tool| {
                tool.output = output;
                tool.status = status;
                tool.error = error;
            });
        }
        self.dirty = true;
    }

    fn replace_streaming(
        &mut self,
        blocks: Vec<Block>,
        error: Option<String>,
        aborted: Option<bool>,
    ) {
        if let Some(entry) = self.entries.iter_mut().rev().find(|entry| {
            matches!(
                entry,
                Entry::Assistant {
                    streaming: true,
                    ..
                }
            )
        }) {
            if let Entry::Assistant {
                blocks: existing,
                streaming,
                error: existing_error,
                aborted: existing_aborted,
            } = entry
            {
                *existing = blocks;
                *existing_error = error;
                if let Some(aborted) = aborted {
                    *streaming = false;
                    *existing_aborted = aborted;
                }
            }
        } else if aborted.is_some() {
            self.entries.push(Entry::Assistant {
                blocks,
                streaming: false,
                error,
                aborted: aborted.unwrap_or(false),
            });
        }
        self.dirty = true;
    }

    fn update_tool(&mut self, id: &str, update: impl FnOnce(&mut Tool)) {
        if let Some(Entry::Tool(tool)) = self
            .entries
            .iter_mut()
            .find(|entry| matches!(entry, Entry::Tool(tool) if tool.id == id))
        {
            update(tool);
        }
        self.dirty = true;
    }

    pub fn handle_key(&mut self, key: &Key) {
        if self.overlay.is_some() {
            self.handle_overlay_key(key);
            return;
        }
        if key.name == "paste" {
            self.insert_text(key.text.as_deref().unwrap_or_default());
            return;
        }
        if let Some(text) = key.typed() {
            self.insert_text(text);
            return;
        }
        match key.name.as_str() {
            "enter" if key.shift || key.alt => self.insert_text("\n"),
            "enter" => self.submit(),
            "backspace" => self.backspace(),
            "delete" => self.delete_forward(),
            "left" => self.move_cursor(-1),
            "right" => self.move_cursor(1),
            "home" => self.move_to_line(true),
            "end" => self.move_to_line(false),
            "up" => self.history_prev(),
            "down" => self.history_next(),
            "escape" => {
                self.draft.clear();
                self.cursor = 0;
                self.note = None;
                self.dirty = true;
            }
            "tab" => self.insert_text(" "),
            "page_up" => {}
            "page_down" => {}
            _ => match key.name.as_str() {
                name if key.ctrl && name == "c" => {
                    if self.streaming {
                        let _ = self.rpc.send_simple("abort");
                        self.note = Some("aborting…".to_string());
                        self.dirty = true;
                    } else {
                        self.quit = true;
                    }
                }
                name if key.ctrl && name == "d" && self.draft.is_empty() => self.quit = true,
                name if key.ctrl && name == "j" => self.insert_text("\n"),
                name if key.ctrl && name == "o" => {
                    self.show_thinking = !self.show_thinking;
                    self.dirty = true;
                }
                name if key.ctrl && name == "u" => {
                    self.draft = self.draft.split_off(self.cursor);
                    self.cursor = 0;
                    self.dirty = true;
                }
                name if key.ctrl && name == "k" => {
                    self.draft.truncate(self.cursor);
                    self.dirty = true;
                }
                name if key.ctrl && name == "a" => {
                    self.cursor = 0;
                    self.dirty = true;
                }
                name if key.ctrl && name == "e" => {
                    self.cursor = self.draft.chars().count();
                    self.dirty = true;
                }
                name if key.ctrl && name == "w" => self.delete_word(),
                name if key.ctrl && name == "l" => self.dirty = true,
                _ => {}
            },
        }
    }

    fn handle_overlay_key(&mut self, key: &Key) {
        let Some(overlay) = self.overlay.clone() else {
            return;
        };
        match (overlay, key.name.as_str()) {
            (_, "escape") => {
                self.overlay = None;
                self.dirty = true;
            }
            (Overlay::Model { models, selected }, "up") => {
                self.overlay = Some(Overlay::Model {
                    models,
                    selected: selected.saturating_sub(1),
                });
                self.dirty = true;
            }
            (Overlay::Model { models, selected }, "down") => {
                let next = if models.is_empty() {
                    0
                } else {
                    (selected + 1).min(models.len() - 1)
                };
                self.overlay = Some(Overlay::Model {
                    models,
                    selected: next,
                });
                self.dirty = true;
            }
            (Overlay::Model { models, selected }, "enter") => {
                if let Some(choice) = models.get(selected).cloned() {
                    let mut payload = Map::new();
                    payload.insert("provider".to_string(), Value::String(choice.provider));
                    payload.insert("modelId".to_string(), Value::String(choice.id));
                    let _ = self.rpc.send("set_model", payload);
                    self.model = choice.name;
                    self.note = Some("switching model…".to_string());
                }
                self.overlay = None;
                self.dirty = true;
            }
            _ => {}
        }
    }

    pub fn handle_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Send => self.submit(),
            Msg::Focus => {}
            Msg::PickModel(index) => {
                if let Some(Overlay::Model { models, .. }) = self.overlay.clone() {
                    if let Some(choice) = models.get(index).cloned() {
                        let mut payload = Map::new();
                        payload.insert("provider".to_string(), Value::String(choice.provider));
                        payload.insert("modelId".to_string(), Value::String(choice.id));
                        let _ = self.rpc.send("set_model", payload);
                        self.model = choice.name;
                        self.note = Some("switching model…".to_string());
                    }
                }
                self.overlay = None;
                self.dirty = true;
            }
        }
    }

    fn insert_text(&mut self, text: &str) {
        let byte = self.byte_offset(self.cursor);
        self.draft.insert_str(byte, text);
        self.cursor += text.chars().count();
        self.dirty = true;
    }

    fn byte_offset(&self, chars: usize) -> usize {
        self.draft
            .char_indices()
            .nth(chars)
            .map_or(self.draft.len(), |(index, _)| index)
    }

    fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let at = self.byte_offset(self.cursor - 1);
        self.draft.remove(at);
        self.cursor -= 1;
        self.dirty = true;
    }

    fn delete_forward(&mut self) {
        if self.cursor >= self.draft.chars().count() {
            return;
        }
        let at = self.byte_offset(self.cursor);
        self.draft.remove(at);
        self.dirty = true;
    }

    fn delete_word(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let chars: Vec<char> = self.draft.chars().collect();
        let mut start = self.cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        let from = self.byte_offset(start);
        let to = self.byte_offset(self.cursor);
        self.draft.replace_range(from..to, "");
        self.cursor = start;
        self.dirty = true;
    }

    fn move_cursor(&mut self, delta: isize) {
        let count = self.draft.chars().count();
        self.cursor = self.cursor.saturating_add_signed(delta).min(count);
        self.dirty = true;
    }

    fn move_to_line(&mut self, start: bool) {
        let chars: Vec<char> = self.draft.chars().collect();
        let line_start = chars[..self.cursor]
            .iter()
            .rposition(|ch| *ch == '\n')
            .map_or(0, |index| index + 1);
        let line_end = chars[self.cursor..]
            .iter()
            .position(|ch| *ch == '\n')
            .map_or(chars.len(), |index| self.cursor + index);
        self.cursor = if start { line_start } else { line_end };
        self.dirty = true;
    }

    fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let pos = self
            .history
            .len()
            .saturating_sub(1)
            .saturating_sub(self.history_pos);
        if let Some(text) = self.history.get(pos).cloned() {
            self.cursor = text.chars().count();
            self.draft = text;
            self.history_pos = (self.history_pos + 1).min(self.history.len());
            self.dirty = true;
        }
    }

    fn history_next(&mut self) {
        if self.history_pos == 0 {
            return;
        }
        self.history_pos -= 1;
        if self.history_pos == 0 {
            self.draft.clear();
            self.cursor = 0;
        } else {
            let pos = self.history.len().saturating_sub(self.history_pos);
            if let Some(text) = self.history.get(pos).cloned() {
                self.cursor = text.chars().count();
                self.draft = text;
            }
        }
        self.dirty = true;
    }

    fn submit(&mut self) {
        let text = std::mem::take(&mut self.draft);
        self.cursor = 0;
        if text.trim().is_empty() {
            return;
        }
        self.history.push(text.clone());
        self.history_pos = 0;
        self.dirty = true;
        if text.starts_with('/') {
            self.slash(&text);
            return;
        }
        let mut payload = Map::new();
        payload.insert("message".to_string(), Value::String(text));
        if self.streaming {
            payload.insert(
                "streamingBehavior".to_string(),
                Value::String("steer".to_string()),
            );
        }
        let _ = self.rpc.send("prompt", payload);
    }

    fn slash(&mut self, text: &str) {
        let command = text[1..].split_whitespace().next().unwrap_or_default();
        match command {
            "model" => {
                let _ = self.rpc.send_simple("get_available_models");
                self.overlay = Some(Overlay::Model {
                    models: Vec::new(),
                    selected: 0,
                });
                self.note = Some("loading models…".to_string());
            }
            "context" => self.overlay = Some(Overlay::Context),
            "help" => self.overlay = Some(Overlay::Help),
            "new" => {
                let _ = self.rpc.send_simple("new_session");
                self.note = Some("starting new session…".to_string());
            }
            "compact" => {
                let _ = self.rpc.send_simple("compact");
                self.note = Some("compacting…".to_string());
            }
            "clear" => self.entries.clear(),
            "quit" => self.quit = true,
            _ => {
                let mut payload = Map::new();
                payload.insert("message".to_string(), Value::String(text.to_string()));
                let _ = self.rpc.send("prompt", payload);
            }
        }
    }

    pub fn build_view(&self) -> View<Msg> {
        let mut view = View::new().main(self.transcript()).dock(self.dock());
        if let Some(overlay) = &self.overlay {
            view = view.layer(self.overlay_view(overlay));
        }
        view
    }

    fn transcript(&self) -> Node<Msg> {
        if self.entries.is_empty() {
            return ui::col()
                .gap(Gap::Lg)
                .child(
                    ui::card()
                        .key("welcome")
                        .prop("chatPart", "welcome")
                        .child(ui::text("Eukhe").tone(Tone::Accent))
                        .child(ui::text(format!("{} · {}", self.model, self.cwd)).tone(Tone::Muted))
                        .child(
                            ui::text("Ask anything. Type / for commands, @ for files.")
                                .tone(Tone::Muted),
                        ),
                )
                .into();
        }
        let last = self.entries.len().saturating_sub(1);
        let nodes: Vec<Node<Msg>> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| self.entry_node(entry, index, index == last))
            .collect();
        ui::col().gap(Gap::Lg).children(nodes).into()
    }

    fn entry_node(&self, entry: &Entry, index: usize, last: bool) -> Node<Msg> {
        match entry {
            Entry::User(text) => ui::message()
                .key(index)
                .side(MessageSide::End)
                .variant(MessageVariant::Auto)
                .prop("chatPart", "prompt")
                .child(ui::md(text.clone()))
                .into(),
            Entry::Assistant {
                blocks,
                streaming,
                error,
                aborted,
            } => {
                let mut children: Vec<Node<Msg>> = Vec::new();
                for block in blocks {
                    match block {
                        Block::Thinking(text) if !text.trim().is_empty() => children.push(
                            ui::section()
                                .head("Thinking")
                                .collapsible(true)
                                .collapsed(!self.show_thinking)
                                .prop("chatPart", "thought")
                                .prop("live", *streaming)
                                .child(ui::md(text.clone()))
                                .into(),
                        ),
                        Block::Text(text) if !text.trim().is_empty() => {
                            children.push(ui::md(text.clone()).stream(*streaming).into());
                        }
                        _ => {}
                    }
                }
                if let Some(error) = error {
                    children.push(ui::text(error.clone()).tone(Tone::Error).into());
                }
                if children.is_empty() {
                    children.push(ui::text("…").tone(Tone::Muted).into());
                }
                let mut node = ui::message()
                    .key(index)
                    .side(MessageSide::Start)
                    .variant(MessageVariant::Auto)
                    .author("Eukhe")
                    .prop("chatPart", "reply")
                    .prop("interrupted", *aborted)
                    .children(children);
                if *streaming {
                    node = node.pending(true).status("Streaming…");
                } else if last {
                    node = node
                        .actions(vec![IconAction::new("copy")])
                        .reveal(Reveal::Always);
                }
                node.into()
            }
            Entry::Tool(tool) => {
                let (title, target, target_kind) = tool_identity(tool);
                let status = match tool.status {
                    ToolStatus::Running => Status::Running,
                    ToolStatus::Done => Status::Done,
                    ToolStatus::Error => Status::Error,
                };
                let mut node = ui::tool(tool.name.clone())
                    .key(index)
                    .title(title)
                    .target(target)
                    .target_kind(target_kind)
                    .status(status)
                    .collapsible(true)
                    .collapsed(true)
                    .preview(ToolPreview::Tail(6));
                if !tool.output.trim().is_empty() {
                    node = node.child(ui::ansi(tool.output.clone()));
                }
                node.into()
            }
            Entry::Notice(text) => ui::rule()
                .key(index)
                .variant(RuleVariant::Note)
                .label(text.clone())
                .tone(Tone::Muted)
                .prop("chatPart", "notice")
                .into(),
        }
    }

    fn dock(&self) -> Node<Msg> {
        let mut rows: Vec<Node<Msg>> = Vec::new();
        if self.streaming {
            rows.push(
                ui::row()
                    .key("working")
                    .gap(Gap::Sm)
                    .prop("chatPart", "working")
                    .child(ui::spinner().style(ui::SpinnerStyle::Starburst))
                    .child(ui::text("Working…").tone(Tone::Muted))
                    .into(),
            );
        }
        let cursor = self
            .draft
            .chars()
            .take(self.cursor)
            .map(char::len_utf16)
            .sum::<usize>();
        rows.push(
            ui::editor()
                .key("ed")
                .text(self.draft.clone())
                .cursor(cursor)
                .placeholder("Message Eukhe… (Enter sends, Ctrl+J newline)")
                .sendable(true)
                .max_lines(8u32)
                .on_send(|_| Msg::Send)
                .on_focus(Msg::Focus)
                .into(),
        );
        if let Some(note) = &self.note {
            rows.push(ui::text(note.clone()).tone(Tone::Muted).into());
        }
        rows.push(self.status_bar());
        ui::col().gap(Gap::Sm).children(rows).into()
    }

    fn status_bar(&self) -> Node<Msg> {
        let mut bar = ui::status().key("bar").child(ui::seg(self.model.clone()));
        if !self.thinking.is_empty() {
            bar = bar.child(ui::seg(self.thinking.clone()));
        }
        if let Some(name) = &self.session_name {
            bar = bar.child(ui::seg(name.clone()));
        }
        if self.cost > 0.0 {
            bar = bar.child(ui::seg(format!("${:.2}", self.cost)));
        }
        if self.queued > 0 {
            bar = bar.child(ui::seg(format!("{} queued", self.queued)).tone(Tone::Info));
        }
        bar = bar.child(ui::seg(self.cwd.clone()).side(Side::Right));
        if self.context_window > 0 {
            let percent = (self.context_tokens as f64 / self.context_window as f64) * 100.0;
            bar = bar.child(
                ui::seg(format!(
                    "{} / {} · {:.0}%",
                    format_count(self.context_tokens),
                    format_count(self.context_window),
                    percent
                ))
                .side(Side::Right),
            );
        }
        bar.into()
    }

    fn overlay_view(&self, overlay: &Overlay) -> Node<Msg> {
        let (title, child): (String, Node<Msg>) = match overlay {
            Overlay::Model { models, selected } => {
                if models.is_empty() {
                    (
                        "Select model".to_string(),
                        ui::text("Loading models…").tone(Tone::Muted).into(),
                    )
                } else {
                    let buttons: Vec<Node<Msg>> = models
                        .iter()
                        .enumerate()
                        .map(|(index, model)| {
                            ui::button(model.name.clone())
                                .key(index)
                                .variant(if index == *selected {
                                    "primary"
                                } else {
                                    "quiet"
                                })
                                .size("sm")
                                .on_click(Msg::PickModel(index))
                                .into()
                        })
                        .collect();
                    (
                        "Select model".to_string(),
                        ui::col().gap(Gap::Xs).children(buttons).into(),
                    )
                }
            }
            Overlay::Context => {
                let percent = if self.context_window > 0 {
                    (self.context_tokens as f64 / self.context_window as f64) * 100.0
                } else {
                    0.0
                };
                let lines: Vec<Node<Msg>> = vec![
                    ui::text(format!("Model      {}", self.model)).into(),
                    ui::text(format!("Provider   {}", self.provider)).into(),
                    ui::text(format!("Thinking   {}", self.thinking)).into(),
                    ui::text(format!(
                        "Session    {}  {}",
                        self.session_name.as_deref().unwrap_or("unnamed"),
                        self.session_id
                    ))
                    .into(),
                    ui::text(format!(
                        "Context    {} / {}  ({:.0}%)",
                        format_count(self.context_tokens),
                        format_count(self.context_window),
                        percent
                    ))
                    .into(),
                    ui::text(format!(
                        "Tokens     input {} · output {}",
                        format_count(self.input_tokens),
                        format_count(self.output_tokens)
                    ))
                    .into(),
                    ui::text(format!("Cost       ${:.2}", self.cost)).into(),
                    ui::text(format!("Workspace  {}", self.cwd)).into(),
                    ui::text("Esc closes").tone(Tone::Muted).into(),
                ];
                (
                    "Context".to_string(),
                    ui::col().gap(Gap::Xs).children(lines).into(),
                )
            }
            Overlay::Help => {
                let lines: Vec<Node<Msg>> = vec![
                    ui::text("/model      pick a model").into(),
                    ui::text("/context    show context usage").into(),
                    ui::text("/new        start a new session").into(),
                    ui::text("/compact    compact the conversation").into(),
                    ui::text("/clear      clear the local transcript").into(),
                    ui::text("/help       this help").into(),
                    ui::text("/quit       exit").into(),
                    ui::text("Enter send · Ctrl+J newline · Ctrl+O thinking · Ctrl+C abort")
                        .tone(Tone::Muted)
                        .into(),
                ];
                (
                    "Commands".to_string(),
                    ui::col().gap(Gap::Xs).children(lines).into(),
                )
            }
        };
        ui::overlay()
            .key("panel")
            .head(title)
            .size(OverlaySize::Lg)
            .prop("modal", true)
            .child(child)
            .into()
    }
}

fn parse_message(message: &Value) -> Vec<Entry> {
    match message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "user" => vec![Entry::User(user_text(message.get("content")))],
        "assistant" => vec![Entry::Assistant {
            blocks: assistant_blocks(message.get("content")),
            streaming: false,
            error: message
                .get("errorMessage")
                .and_then(Value::as_str)
                .map(str::to_string),
            aborted: message.get("stopReason").and_then(Value::as_str) == Some("aborted"),
        }],
        "toolResult" => {
            let id = str_at(message, &["toolCallId"]);
            let error = message
                .get("isError")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            vec![Entry::Tool(Tool {
                id,
                name: str_or(message, "toolName", "tool"),
                args: String::new(),
                status: if error {
                    ToolStatus::Error
                } else {
                    ToolStatus::Done
                },
                output: summarize_result(message),
                error,
            })]
        }
        _ => Vec::new(),
    }
}

fn user_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(block_text)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn block_text(block: &Value) -> Option<String> {
    match block.get("type").and_then(Value::as_str) {
        Some("text") => block
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_string),
        Some("thinking") => block
            .get("thinking")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

fn assistant_blocks(content: Option<&Value>) -> Vec<Block> {
    match content {
        Some(Value::String(text)) => vec![Block::Text(text.clone())],
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|block| match block.get("type").and_then(Value::as_str) {
                Some("text") => block
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|text| Block::Text(text.to_string())),
                Some("thinking") => block
                    .get("thinking")
                    .and_then(Value::as_str)
                    .map(|text| Block::Thinking(text.to_string())),
                Some("reasoning") => block
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|text| Block::Thinking(text.to_string())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn summarize_result(value: &Value) -> String {
    match value.get("content") {
        Some(content) => match content {
            Value::String(text) => text.clone(),
            Value::Array(blocks) => blocks
                .iter()
                .filter_map(block_text)
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        },
        None => value.as_str().map(str::to_string).unwrap_or_default(),
    }
}

fn summarize_args(args: &Value) -> String {
    for key in ["command", "path", "file_path", "pattern", "query"] {
        if let Some(value) = args.get(key).and_then(Value::as_str) {
            return value.chars().take(100).collect();
        }
    }
    serde_json::to_string(args)
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect()
}

fn tool_identity(tool: &Tool) -> (String, String, TargetKind) {
    let target = tool.args.clone();
    match tool.name.as_str() {
        "bash" => ("Bash".to_string(), target, TargetKind::Command),
        "edit" => ("Edit".to_string(), target, TargetKind::Path),
        "read" => ("Read".to_string(), target, TargetKind::Path),
        "write" => ("Write".to_string(), target, TargetKind::Path),
        "grep" | "search" => ("Search".to_string(), target, TargetKind::Pattern),
        other => (other.to_string(), target, TargetKind::Text),
    }
}

fn str_at(value: &Value, path: &[&str]) -> String {
    let mut current = value;
    for key in path {
        match current.get(*key) {
            Some(next) => current = next,
            None => return String::new(),
        }
    }
    current.as_str().unwrap_or_default().to_string()
}

fn str_or(value: &Value, key: &str, fallback: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_string()
}

fn format_count(count: u64) -> String {
    if count >= 1_000_000_000 {
        trim_zero(count as f64 / 1_000_000_000.0) + "B"
    } else if count >= 1_000_000 {
        trim_zero(count as f64 / 1_000_000.0) + "M"
    } else if count >= 1_000 {
        trim_zero(count as f64 / 1_000.0) + "K"
    } else {
        count.to_string()
    }
}

fn trim_zero(value: f64) -> String {
    let text = format!("{value:.1}");
    text.trim_end_matches(".0").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_cursor_math_matches_editor_model() {
        let draft = "a😀b".to_string();
        let cursor = 2usize;
        let byte = draft
            .char_indices()
            .nth(cursor)
            .map_or(draft.len(), |(index, _)| index);
        assert_eq!(byte, 5);
        let utf16: usize = draft.chars().take(cursor).map(char::len_utf16).sum();
        assert_eq!(utf16, 3);
    }

    #[test]
    fn tool_identity_keeps_command_and_path_kinds() {
        let bash = Tool {
            id: "1".into(),
            name: "bash".into(),
            args: "ls -la".into(),
            status: ToolStatus::Done,
            output: String::new(),
            error: false,
        };
        let (_, _, kind) = tool_identity(&bash);
        assert_eq!(kind, TargetKind::Command);
        let read = Tool {
            name: "read".into(),
            args: "src/main.rs".into(),
            ..bash
        };
        let (_, _, kind) = tool_identity(&read);
        assert_eq!(kind, TargetKind::Path);
    }
}
