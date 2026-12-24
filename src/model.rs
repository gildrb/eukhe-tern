use std::collections::BTreeMap;

use crate::autocomplete::CompletionState;
use crate::editor::Draft;
use crate::protocol::{AgentMessage, CommandInfo, ContentBlock, ModelCost, ModelInfo, ToolDetails};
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
    OpenUsage,
    OpenContext,
    CloseOverlay,
    CycleThinking,
    RefreshStats,
    PickerSelect(String),
    PickerActivate(String),
    PickerScope(String),
    PickerLevel(String),
    ClearPickerQuery,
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

#[derive(Debug, Clone, PartialEq)]
pub struct ModelChoice {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub cost: ModelCost,
    pub context_window: u64,
    pub max_tokens: u64,
    pub reasoning: bool,
    pub vision: bool,
    /// The levels this model offers, in ladder order.
    pub thinking_levels: Vec<String>,
}

/// The thinking ladder, low to high, shared by the wire names and the picker.
pub const THINKING_LADDER: [&str; 7] = [
    "off", "minimal", "low", "medium", "high", "xhigh", "max",
];

impl ModelChoice {
    pub fn selector(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }

    /// No token price: both legs are free.
    pub fn is_free(&self) -> bool {
        self.cost.input <= 0.0 && self.cost.output <= 0.0
    }
}

impl From<&ModelInfo> for ModelChoice {
    fn from(model: &ModelInfo) -> Self {
        let reasoning = model.reasoning
            || model
                .thinking_level_map
                .values()
                .any(|entry| entry.is_some());
        let thinking_levels = offered_thinking_levels(&model.thinking_level_map, reasoning);
        ModelChoice {
            provider: model.provider.clone(),
            id: model.id.clone(),
            name: model.name.clone().unwrap_or_else(|| model.id.clone()),
            cost: ModelCost {
                input: model.cost.input,
                output: model.cost.output,
                cache_read: model.cost.cache_read,
                cache_write: model.cost.cache_write,
            },
            context_window: model.context_window,
            max_tokens: model.max_tokens,
            reasoning,
            vision: model.input.iter().any(|part| part == "image"),
            thinking_levels,
        }
    }
}

/// The levels a model offers, following Eukhe's ladder rule: an explicit
/// map entry decides the level (`null` removes it, a string offers it); a
/// level the map does not name falls back to the default ladder for a
/// reasoning model (`off`, `minimal`, `low`, `medium`, `high`) or `off`
/// for a plain one.
fn offered_thinking_levels(
    map: &BTreeMap<String, Option<String>>,
    reasoning: bool,
) -> Vec<String> {
    const REASONING_DEFAULTS: [&str; 5] = ["off", "minimal", "low", "medium", "high"];
    let mut levels = Vec::new();
    for level in THINKING_LADDER {
        match map.get(level) {
            Some(Some(_)) => levels.push(level.to_string()),
            Some(None) => {}
            None => {
                let defaulted = if reasoning {
                    REASONING_DEFAULTS.contains(&level)
                } else {
                    level == "off"
                };
                if defaulted {
                    levels.push(level.to_string());
                }
            }
        }
    }
    levels
}

/// The open model picker: scope, search text, selection and the thinking
/// level the slider moved to before the model was picked.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelPickerState {
    pub scope: String,
    pub query: String,
    pub selected: Option<String>,
    pub pending_level: Option<String>,
    pub loading: bool,
}

impl ModelPickerState {
    pub fn new(selected: Option<String>, loading: bool) -> Self {
        Self {
            scope: "all".to_string(),
            query: String::new(),
            selected,
            pending_level: None,
            loading,
        }
    }

    pub fn scope_matches(&self, model: &ModelChoice) -> bool {
        match self.scope.strip_prefix("provider:") {
            Some(provider) => model.provider == provider,
            None => true,
        }
    }

    pub fn matches(&self, model: &ModelChoice) -> bool {
        if !self.scope_matches(model) {
            return false;
        }
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        model.name.to_lowercase().contains(&query)
            || model.id.to_lowercase().contains(&query)
            || model.selector().to_lowercase().contains(&query)
            || provider_label(&model.provider).to_lowercase().contains(&query)
    }
}

/// Display label of a provider id.
pub fn provider_label(provider: &str) -> String {
    match provider {
        "openrouter" => "OpenRouter".to_string(),
        "openai-codex" => "OpenAI Codex".to_string(),
        "anthropic" => "Anthropic".to_string(),
        "zai" => "Z.AI".to_string(),
        "xai" => "xAI".to_string(),
        "kimi-coding" => "Kimi Coding".to_string(),
        "moonshotai" => "Moonshot AI".to_string(),
        "qwen4-local" => "qwen4-local".to_string(),
        other => other
            .split(['-', '_'])
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// The rung of `level` on the thinking ladder, or 0 for an unknown name.
fn ladder_rung(level: &str) -> usize {
    THINKING_LADDER
        .iter()
        .position(|rung| *rung == level)
        .unwrap_or(0)
}

/// `level` clamped to an offered ladder: the requested rung when offered,
/// else the next higher offered rung, else the next lower one; `off` when
/// the model offers none.
pub fn clamped_level(levels: &[String], level: &str) -> Option<String> {
    if levels.is_empty() {
        return Some("off".to_string());
    }
    if levels.iter().any(|offered| offered == level) {
        return Some(level.to_string());
    }
    let wanted = ladder_rung(level);
    levels
        .iter()
        .filter(|offered| ladder_rung(offered) >= wanted)
        .min_by_key(|offered| ladder_rung(offered))
        .or_else(|| {
            levels
                .iter()
                .filter(|offered| ladder_rung(offered) <= wanted)
                .max_by_key(|offered| ladder_rung(offered))
        })
        .cloned()
}

/// Short label of a thinking level on the picker slider.
pub fn thinking_label(level: &str) -> &str {
    match level {
        "off" => "Off",
        "minimal" => "Min",
        "low" => "Low",
        "medium" => "Med",
        "high" => "High",
        "xhigh" => "XHigh",
        "max" => "Max",
        other => other,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    Model(ModelPickerState),
    Context,
    Usage,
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
    pub model_id: String,
    pub provider: String,
    pub thinking: String,
    pub streaming: bool,
    pub session_id: String,
    /// The durable session storage path Eukhe reports, used to reopen the
    /// session in another directory after Tern's `session.move`.
    pub session_file: Option<String>,
    pub session_name: Option<String>,
    pub context_tokens: u64,
    pub context_window: u64,
    pub auto_compaction: bool,
    pub cost: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total_tokens: u64,
    pub user_messages: u64,
    pub assistant_messages: u64,
    pub tool_calls: u64,
    pub tool_results: u64,
    pub rate: Option<f64>,
    pub rate_samples: std::collections::VecDeque<(u64, u64)>,
    pub turn_started_at_ms: Option<u64>,
    /// When the session stats last landed, for the usage panel's age.
    pub stats_updated_at_ms: Option<u64>,
    /// Set when a turn or compaction finished, so the loop refreshes the
    /// stats once the batch is folded.
    pub needs_stats_refresh: bool,
    /// A notice held until the freshly started backend answers with its
    /// message history, so the reset `get_messages` does not erase it.
    pub pending_notice: Option<String>,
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
            model_id: String::new(),
            provider: String::new(),
            thinking: String::new(),
            streaming: false,
            session_id: String::new(),
            session_file: None,
            session_name: None,
            context_tokens: 0,
            context_window: 0,
            auto_compaction: false,
            cost: 0.0,
            input_tokens: 0,
            output_tokens: 0,
            cache_read: 0,
            cache_write: 0,
            total_tokens: 0,
            user_messages: 0,
            assistant_messages: 0,
            tool_calls: 0,
            tool_results: 0,
            rate: None,
            rate_samples: std::collections::VecDeque::new(),
            turn_started_at_ms: None,
            stats_updated_at_ms: None,
            needs_stats_refresh: false,
            pending_notice: None,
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

    pub fn current_selector(&self) -> Option<String> {
        (!self.provider.is_empty() && !self.model_id.is_empty())
            .then(|| format!("{}/{}", self.provider, self.model_id))
    }

    pub fn current_model(&self) -> Option<&ModelChoice> {
        self.models
            .iter()
            .find(|model| model.provider == self.provider && model.id == self.model_id)
    }

    pub fn model_by_selector(&self, selector: &str) -> Option<&ModelChoice> {
        self.models
            .iter()
            .find(|model| model.selector() == selector)
    }

    /// The models the open picker shows, in display order: the current
    /// model leads the unfiltered catalog, as in the reference picker's
    /// Recent group.
    pub fn visible_models(&self) -> Vec<usize> {
        let Some(Overlay::Model(picker)) = self.overlay.as_ref() else {
            return Vec::new();
        };
        let mut visible: Vec<usize> = self
            .models
            .iter()
            .enumerate()
            .filter(|(_, model)| picker.matches(model))
            .map(|(index, _)| index)
            .collect();
        if picker.query.trim().is_empty() && picker.scope == "all" {
            if let Some(current) = self.current_selector() {
                if let Some(position) = visible
                    .iter()
                    .position(|&index| self.models[index].selector() == current)
                {
                    let index = visible.remove(position);
                    visible.insert(0, index);
                }
            }
        }
        visible
    }

    /// Moves the picker selection `delta` visible rows, clamping at both
    /// ends.
    pub fn move_picker_selection(&mut self, delta: isize) {
        let visible = self.visible_models();
        if visible.is_empty() {
            return;
        }
        let Some(Overlay::Model(picker)) = self.overlay.as_mut() else {
            return;
        };
        let current = picker
            .selected
            .as_deref()
            .and_then(|selected| {
                visible
                    .iter()
                    .position(|&index| self.models[index].selector() == selected)
            })
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, visible.len() as isize - 1) as usize;
        let selector = self.models[visible[next]].selector();
        if picker.selected.as_deref() != Some(selector.as_str()) {
            picker.selected = Some(selector);
        }
        self.dirty = true;
    }

    /// Makes sure the picker selects a visible model after the scope or
    /// query changed.
    pub fn settle_picker_selection(&mut self) {
        let visible = self.visible_models();
        let Some(Overlay::Model(picker)) = self.overlay.as_mut() else {
            return;
        };
        let still_visible = picker.selected.as_deref().is_some_and(|selected| {
            visible
                .iter()
                .any(|&index| self.models[index].selector() == selected)
        });
        if !still_visible {
            picker.selected = visible
                .first()
                .map(|&index| self.models[index].selector());
        }
    }

    /// The provider scopes of the open picker, sorted by label, with counts.
    pub fn provider_scopes(&self) -> Vec<(String, String, usize)> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for model in &self.models {
            *counts.entry(model.provider.clone()).or_default() += 1;
        }
        let mut scopes: Vec<(String, String, usize)> = counts
            .into_iter()
            .map(|(provider, count)| (provider_label(&provider), provider, count))
            .collect();
        scopes.sort_by_key(|(label, _, _)| label.to_lowercase());
        scopes
    }

    /// The thinking level the picker shows for its selected model: the
    /// slider's pending step, else the session's level clamped to the
    /// model's offered ladder.
    pub fn picker_level(&self) -> Option<String> {
        let Some(Overlay::Model(picker)) = self.overlay.as_ref() else {
            return None;
        };
        let selected = picker
            .selected
            .as_deref()
            .and_then(|selector| self.model_by_selector(selector))?;
        if let Some(pending) = picker.pending_level.as_ref() {
            if selected.thinking_levels.contains(pending) {
                return Some(pending.clone());
            }
        }
        clamped_level(&selected.thinking_levels, &self.thinking)
    }

    /// Steps the picker's thinking slider `delta` supported levels.
    pub fn step_picker_level(&mut self, delta: isize) {
        let Some(current_level) = self.picker_level() else {
            return;
        };
        let Some(Overlay::Model(picker)) = self.overlay.as_ref() else {
            return;
        };
        let Some(selected) = picker
            .selected
            .as_deref()
            .and_then(|selector| self.model_by_selector(selector))
        else {
            return;
        };
        let levels = &selected.thinking_levels;
        if levels.is_empty() {
            return;
        }
        let current = levels
            .iter()
            .position(|step| *step == current_level)
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, levels.len() as isize - 1) as usize;
        let next_level = levels[next].clone();
        if let Some(Overlay::Model(picker)) = self.overlay.as_mut() {
            picker.pending_level = Some(next_level);
        }
        self.dirty = true;
    }

    /// Records an output-token count from the streaming message and
    /// computes the generation rate over the last few seconds.
    pub fn record_output_rate(&mut self, now_ms: u64, tokens: u64) {
        if self
            .rate_samples
            .back()
            .is_some_and(|&(_, last)| tokens < last)
        {
            self.rate_samples.clear();
        }
        self.rate_samples.push_back((now_ms, tokens));
        while let Some(&(at, _)) = self.rate_samples.front() {
            if now_ms.saturating_sub(at) > 3_000 {
                self.rate_samples.pop_front();
            } else {
                break;
            }
        }
        if let (Some(&(first_at, first_tokens)), Some(&(last_at, last_tokens))) =
            (self.rate_samples.front(), self.rate_samples.back())
        {
            let elapsed_ms = last_at.saturating_sub(first_at);
            if elapsed_ms >= 200 && last_tokens > first_tokens {
                self.rate =
                    Some((last_tokens - first_tokens) as f64 / (elapsed_ms as f64 / 1_000.0));
            }
        }
        self.dirty = true;
    }

    pub fn reset_rate(&mut self) {
        self.rate = None;
        self.rate_samples.clear();
    }

    /// Prepares the view for a backend restarted in `cwd`. `fresh` means
    /// the session could not be reopened there, so every session-scoped
    /// field resets; otherwise only the workspace and notice move.
    pub fn apply_move(&mut self, cwd: String, fresh: bool) {
        if fresh {
            self.entries.clear();
            self.tool_collapsed.clear();
            self.history_pos = 0;
            self.session_id.clear();
            self.session_file = None;
            self.session_name = None;
            self.context_tokens = 0;
            self.context_window = 0;
            self.auto_compaction = false;
            self.cost = 0.0;
            self.input_tokens = 0;
            self.output_tokens = 0;
            self.cache_read = 0;
            self.cache_write = 0;
            self.total_tokens = 0;
            self.user_messages = 0;
            self.assistant_messages = 0;
            self.tool_calls = 0;
            self.tool_results = 0;
            self.stats_updated_at_ms = None;
            self.streaming = false;
            self.turn_started_at_ms = None;
            self.reset_rate();
            self.attachments.clear();
            self.queued = 0;
        }
        self.overlay = None;
        self.completion = None;
        self.note = None;
        self.pending_notice = Some(format!("Moved to {cwd}"));
        self.files = crate::autocomplete::load_workspace_files(&cwd);
        self.cwd = cwd;
        self.dirty = true;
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
