use std::collections::BTreeMap;

use crate::autocomplete::CompletionState;
use crate::editor::Draft;
use crate::protocol::{AgentMessage, CommandInfo, ContentBlock, ModelInfo, ToolDetails};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text(String),
    Thinking(String),
}

impl Block {
    pub fn from_content(block: &ContentBlock) -> Option<Self> {
        match block {
            ContentBlock::Text { text } => Some(Block::Text(text.clone())),
            ContentBlock::Thinking { thinking } => Some(Block::Thinking(thinking.clone())),
            ContentBlock::Reasoning { text } => Some(Block::Thinking(text.clone())),
            // A tool call is its own entry, not part of the reply's text.
            ContentBlock::ToolCall { .. } => None,
            ContentBlock::Image { .. } => None,
            ContentBlock::Other => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Focus,
    Submit,
    Stop,
    OpenModel,
    SelectItem(String),
    ActivateItem(String),
    ToggleTool { id: String, collapsed: bool },
}

pub fn blocks_of(message: &AgentMessage) -> Vec<Block> {
    message
        .blocks()
        .iter()
        .filter_map(Block::from_content)
        .collect()
}

/// The tool calls an assistant message carries, as pending tools keyed by
/// their call id. Eukhe reports a call inside the message that made it; the
/// execution events then settle that same id.
pub fn pending_tools(message: &AgentMessage) -> Vec<Tool> {
    message
        .blocks()
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolCall {
                id,
                name,
                arguments,
            } => Some(Tool::new(id.clone(), name.clone(), arguments.clone())),
            _ => None,
        })
        .collect()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Done,
    Error,
}

impl ToolStatus {
    pub fn from_error(is_error: bool) -> Self {
        if is_error {
            ToolStatus::Error
        } else {
            ToolStatus::Done
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub args: Value,
    pub status: ToolStatus,
    pub output: String,
    pub error: bool,
    pub details: ToolDetails,
    pub started_at_ms: Option<u64>,
    pub ended_at_ms: Option<u64>,
    pub partial: bool,
}

/// Tool-call lifecycle as presented on a tool card (tool-cards §2).
/// Derived once by [`Tool::tool_status`] instead of re-derived at each
/// render site from loose flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolPhase {
    Pending,
    Running,
    Done,
    Errored,
    Cancelled,
}

impl Tool {
    pub fn new(id: impl Into<String>, name: impl Into<String>, args: Value) -> Self {
        Tool {
            id: id.into(),
            name: name.into(),
            args,
            status: ToolStatus::Running,
            output: String::new(),
            error: false,
            details: ToolDetails::default(),
            started_at_ms: None,
            ended_at_ms: None,
            partial: false,
        }
    }

    /// The settled presentation phase of this call: `Pending` before any
    /// execution start, `Running` while started and unsettled, `Done` or
    /// `Errored` from the final result, and `Cancelled` when the call was
    /// sealed without a final result (abort or partial seal).
    pub fn tool_status(&self) -> ToolPhase {
        match self.status {
            ToolStatus::Done => ToolPhase::Done,
            ToolStatus::Error => ToolPhase::Errored,
            ToolStatus::Running => {
                if self.ended_at_ms.is_some() {
                    ToolPhase::Cancelled
                } else if self.started_at_ms.is_some() {
                    ToolPhase::Running
                } else {
                    ToolPhase::Pending
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    User(String),
    Assistant {
        blocks: Vec<Block>,
        streaming: bool,
        error: Option<String>,
        aborted: bool,
        started_at_ms: Option<u64>,
        settled_at_ms: Option<u64>,
    },
    Tool(Box<Tool>),
    Notice(String),
}

impl Entry {
    pub fn user(text: String) -> Self {
        Entry::User(text)
    }

    pub fn assistant(message: &AgentMessage, streaming: bool) -> Self {
        Entry::assistant_at(message, streaming, None, None)
    }

    pub fn assistant_at(
        message: &AgentMessage,
        streaming: bool,
        started_at_ms: Option<u64>,
        settled_at_ms: Option<u64>,
    ) -> Self {
        Entry::Assistant {
            blocks: blocks_of(message),
            streaming,
            error: message.error_message.clone(),
            aborted: message.aborted(),
            started_at_ms,
            settled_at_ms,
        }
    }

    pub fn tool(tool: Tool) -> Self {
        Entry::Tool(Box::new(tool))
    }

    pub fn notice(text: String) -> Self {
        Entry::Notice(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub provider: String,
    pub id: String,
    pub name: String,
}

impl From<&ModelInfo> for ModelChoice {
    fn from(model: &ModelInfo) -> Self {
        ModelChoice {
            provider: model.provider.clone(),
            id: model.id.clone(),
            name: model.name.clone().unwrap_or_else(|| model.id.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    Model {
        models: Vec<ModelChoice>,
        selected: usize,
    },
    Context,
    Help,
}

/// A pending user attachment shown with the draft. Images carry their raw
/// base64 payload plus whatever dimensions/progress the host knows, and
/// the blob id the session registered the bytes under — `None` while the
/// bytes are still in flight, which is the chip's progress state.
#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    Image {
        data: String,
        mime: String,
        width: Option<u32>,
        height: Option<u32>,
        progress: Option<f64>,
        blob: Option<String>,
    },
    TextChip {
        text: String,
    },
}

pub struct App {
    pub entries: Vec<Entry>,
    pub draft: Draft,
    pub history: Vec<String>,
    pub history_pos: usize,
    pub model: String,
    pub provider: String,
    pub thinking: String,
    pub streaming: bool,
    pub session_id: String,
    pub session_name: Option<String>,
    pub context_tokens: u64,
    pub context_window: u64,
    pub cost: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cwd: String,
    pub note: Option<String>,
    pub overlay: Option<Overlay>,
    pub completion: Option<CompletionState>,
    pub models: Vec<ModelChoice>,
    pub commands: Vec<CommandInfo>,
    pub files: Vec<String>,
    pub attachments: Vec<Attachment>,
    pub quit: bool,
    pub dirty: bool,
    pub queued: u64,
    /// Tool cards the user has explicitly folded (`true`) or opened
    /// (`false`), keyed by the card's tool id. Absent means the card
    /// follows its phase: open while running, folded once settled.
    pub tool_collapsed: BTreeMap<String, bool>,
}

impl App {
    pub fn new(cwd: String) -> Self {
        let files = crate::autocomplete::load_workspace_files(&cwd);
        Self {
            entries: Vec::new(),
            draft: Draft::new(),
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
            completion: None,
            models: Vec::new(),
            commands: Vec::new(),
            files,
            attachments: Vec::new(),
            quit: false,
            dirty: true,
            queued: 0,
            tool_collapsed: BTreeMap::new(),
        }
    }

    /// Whether `tool`'s card is folded right now: the user's explicit
    /// choice when they made one, else open while the call runs and folded
    /// once it settles.
    pub fn tool_collapsed(&self, tool: &Tool) -> bool {
        self.tool_collapsed
            .get(&tool.id)
            .copied()
            .unwrap_or(tool.tool_status() != ToolPhase::Running)
    }

    /// Records the user's fold choice for the tool card `id` and marks the
    /// view dirty so the next render carries it.
    pub fn set_tool_collapsed(&mut self, id: &str, collapsed: bool) {
        if id.is_empty() || self.tool_collapsed.get(id) == Some(&collapsed) {
            return;
        }
        self.tool_collapsed.insert(id.to_string(), collapsed);
        self.dirty = true;
    }

    pub fn context_percent(&self) -> f64 {
        if self.context_window == 0 {
            0.0
        } else {
            self.context_tokens as f64 / self.context_window as f64 * 100.0
        }
    }

    pub fn set_note(&mut self, note: String) {
        self.note = Some(note);
        self.dirty = true;
    }

    pub fn push_entry(&mut self, entry: Entry) {
        self.entries.push(entry);
        self.dirty = true;
    }

    pub fn replace_streaming(
        &mut self,
        blocks: Vec<Block>,
        error: Option<String>,
        aborted: Option<bool>,
        now_ms: u64,
    ) {
        let streaming = aborted.is_none();
        let aborted = aborted.unwrap_or(false);
        if let Some(Entry::Assistant {
            blocks: existing,
            streaming: is_streaming,
            error: existing_error,
            aborted: existing_aborted,
            started_at_ms,
            settled_at_ms,
        }) = self.entries.iter_mut().rev().find(|entry| {
            matches!(
                entry,
                Entry::Assistant {
                    streaming: true,
                    ..
                }
            )
        }) {
            *existing = blocks;
            *is_streaming = streaming;
            *existing_error = error;
            *existing_aborted = aborted;
            if started_at_ms.is_none() {
                *started_at_ms = Some(now_ms);
            }
            if !streaming {
                *settled_at_ms = Some(now_ms);
            }
        } else {
            self.entries.push(Entry::Assistant {
                blocks,
                streaming,
                error,
                aborted,
                started_at_ms: Some(now_ms),
                settled_at_ms: (!streaming).then_some(now_ms),
            });
        }
        self.dirty = true;
    }

    pub fn update_tool(&mut self, id: &str, update: impl FnOnce(&mut Tool)) {
        if let Some(Entry::Tool(tool)) = self
            .entries
            .iter_mut()
            .find(|entry| matches!(entry, Entry::Tool(tool) if tool.id == id))
        {
            update(tool);
        }
        self.dirty = true;
    }

    /// Creates the tool entry for `tool` when its call id is not known yet,
    /// and leaves the existing one alone otherwise. The call id is the fact
    /// that identifies a tool: the assistant message that asked for it and
    /// the execution events that settle it share it.
    pub fn ensure_tool(&mut self, tool: Tool) {
        let known = self
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Tool(existing) if existing.id == tool.id));
        if !known {
            self.entries.push(Entry::tool(tool));
            self.dirty = true;
        }
    }

    /// omp-style vision markers for the image attachments, e.g.
    /// `[Image #1, 1024x768] [Image #2]`, empty when there are none.
    pub fn vision_markers(&self) -> String {
        let mut parts = Vec::new();
        for (index, attachment) in self.attachments.iter().enumerate() {
            if let Attachment::Image { width, height, .. } = attachment {
                let marker = match (width, height) {
                    (Some(w), Some(h)) => format!("[Image #{}, {}x{}]", index + 1, w, h),
                    _ => format!("[Image #{}]", index + 1),
                };
                parts.push(marker);
            }
        }
        parts.join(" ")
    }
}
