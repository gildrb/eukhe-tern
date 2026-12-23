use crate::autocomplete::CompletionState;
use crate::editor::Draft;
use crate::protocol::{AgentMessage, CommandInfo, ContentBlock, ModelInfo};
use crate::rpc::Rpc;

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
            ContentBlock::Other => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Focus,
    SelectItem(String),
    ActivateItem(String),
}

pub fn blocks_of(message: &AgentMessage) -> Vec<Block> {
    message
        .blocks()
        .iter()
        .filter_map(Block::from_content)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub args: String,
    pub status: ToolStatus,
    pub output: String,
    pub error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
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

impl Entry {
    pub fn user(text: String) -> Self {
        Entry::User(text)
    }

    pub fn assistant(message: &AgentMessage, streaming: bool) -> Self {
        Entry::Assistant {
            blocks: blocks_of(message),
            streaming,
            error: message.error_message.clone(),
            aborted: message.aborted(),
        }
    }

    pub fn tool(tool: Tool) -> Self {
        Entry::Tool(tool)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Model {
        models: Vec<ModelChoice>,
        selected: usize,
    },
    Context,
    Help,
}

pub struct App {
    pub rpc: Rpc,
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
    pub quit: bool,
    pub dirty: bool,
    pub queued: u64,
}

impl App {
    pub fn new(rpc: Rpc, cwd: String) -> Self {
        let files = crate::autocomplete::load_workspace_files(&cwd);
        Self {
            rpc,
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
            quit: false,
            dirty: true,
            queued: 0,
        }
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
    ) {
        let streaming = aborted.is_none();
        let aborted = aborted.unwrap_or(false);
        if let Some(Entry::Assistant {
            blocks: existing,
            streaming: is_streaming,
            error: existing_error,
            aborted: existing_aborted,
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
        } else if !streaming {
            self.entries.push(Entry::Assistant {
                blocks,
                streaming,
                error,
                aborted,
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
}
