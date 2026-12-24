use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Frame {
    Response {
        command: String,
        success: bool,
        #[serde(default)]
        data: Value,
        #[serde(default)]
        error: Option<String>,
    },
    AgentStart,
    AgentEnd,
    MessageStart {
        message: AgentMessage,
    },
    MessageUpdate {
        message: AgentMessage,
        #[serde(default)]
        output_tokens: Option<u64>,
    },
    MessageEnd {
        message: AgentMessage,
    },
    ToolExecutionStart {
        tool_call_id: String,
        tool_name: String,
        #[serde(default)]
        args: Value,
    },
    ToolExecutionUpdate {
        tool_call_id: String,
        #[serde(default)]
        partial_result: Value,
    },
    ToolExecutionEnd {
        tool_call_id: String,
        #[serde(default)]
        result: Value,
        #[serde(default)]
        is_error: bool,
    },
    TurnEnd {
        #[serde(default)]
        error: Option<String>,
    },
    SessionInfoChanged {
        #[serde(default)]
        name: Option<String>,
    },
    ThinkingLevelChanged {
        level: String,
    },
    CompactionStart,
    CompactionEnd,
    AutoRetryStart {
        #[serde(default)]
        error_message: Option<String>,
    },
    AutoRetryEnd,
    #[serde(other)]
    Other,
}

impl Frame {
    pub fn parse(line: &str) -> Option<Self> {
        serde_json::from_str(line).ok()
    }
}

pub fn decode<T: DeserializeOwned>(data: &Value) -> Option<T> {
    serde_json::from_value(data.clone()).ok()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMessage {
    pub role: String,
    #[serde(default)]
    pub content: Option<MessageContent>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub stop_reason: Option<String>,
    #[serde(default)]
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub is_error: Option<bool>,
}

impl AgentMessage {
    pub fn blocks(&self) -> Vec<ContentBlock> {
        match self.content.as_ref() {
            Some(MessageContent::Text(text)) => vec![ContentBlock::Text { text: text.clone() }],
            Some(MessageContent::Blocks(blocks)) => blocks.clone(),
            None => Vec::new(),
        }
    }

    pub fn text(&self) -> String {
        self.blocks()
            .iter()
            .filter_map(ContentBlock::text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn aborted(&self) -> bool {
        self.stop_reason.as_deref() == Some("aborted")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum MessageContent {
    Text(String),
    Blocks(Vec<ContentBlock>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Thinking {
        thinking: String,
    },
    Reasoning {
        #[serde(default)]
        text: String,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    ToolCall {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        arguments: Value,
    },
    #[serde(other)]
    Other,
}

impl ContentBlock {
    pub fn text(&self) -> Option<String> {
        match self {
            ContentBlock::Text { text } => Some(text.clone()),
            ContentBlock::Thinking { thinking } => Some(thinking.clone()),
            ContentBlock::Reasoning { text } => Some(text.clone()),
            ContentBlock::ToolCall { .. } => None,
            ContentBlock::Image { .. } => None,
            ContentBlock::Other => None,
        }
    }

    pub fn image(&self) -> Option<(&str, &str)> {
        match self {
            ContentBlock::Image { data, mime_type } => Some((data, mime_type)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolOutput {
    #[serde(default)]
    pub content: Vec<ContentBlock>,
    #[serde(default)]
    pub details: Option<Value>,
}

impl ToolOutput {
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter_map(ContentBlock::text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn decoded_details(&self, tool_name: &str) -> ToolDetails {
        decode_tool_details(tool_name, self.details.as_ref().unwrap_or(&Value::Null))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BashDetails {
    pub command: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    pub path: String,
    pub diff: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonDetails {
    pub status: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
    #[serde(default)]
    pub kernel_restarted: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobDetails {
    pub job_id: String,
    #[serde(default)]
    pub schedule: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub run_count: u64,
}

/// Typed view of a tool result's `details` field. Decoded once at the
/// protocol boundary from the RPC surface shapes; shapes the daemon adds
/// later land verbatim in `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolDetails {
    Bash(BashDetails),
    Diff { files: Vec<DiffFile> },
    Python(PythonDetails),
    Job(JobDetails),
    Other(Value),
}

impl Default for ToolDetails {
    fn default() -> Self {
        ToolDetails::Other(Value::Null)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum DiffWire {
    Files { files: Vec<DiffFile> },
    Single { diff: String },
}

fn decode_diff(details: &Value) -> Option<ToolDetails> {
    match serde_json::from_value::<DiffWire>(details.clone()).ok()? {
        DiffWire::Files { files } => Some(ToolDetails::Diff { files }),
        DiffWire::Single { diff } => Some(ToolDetails::Diff {
            files: vec![DiffFile {
                path: String::new(),
                diff,
            }],
        }),
    }
}

/// Decode a tool result's `details` JSON into the typed shape documented in
/// the RPC surface. `tool_name` picks the expected shape first; the untagged
/// probe then covers other tools whose details match a documented shape,
/// and everything else stays raw in `Other`.
pub fn decode_tool_details(tool_name: &str, details: &Value) -> ToolDetails {
    let hinted = match tool_name {
        "bash" | "exec" => decode::<BashDetails>(details).map(ToolDetails::Bash),
        "edit" | "apply_patch" | "multi_edit" | "write" => decode_diff(details),
        "python" | "ipython" => decode::<PythonDetails>(details).map(ToolDetails::Python),
        _ => None,
    };
    hinted
        .or_else(|| decode::<BashDetails>(details).map(ToolDetails::Bash))
        .or_else(|| decode_diff(details))
        .or_else(|| decode::<JobDetails>(details).map(ToolDetails::Job))
        .or_else(|| decode::<PythonDetails>(details).map(ToolDetails::Python))
        .unwrap_or_else(|| ToolDetails::Other(details.clone()))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromptImage {
    #[serde(rename = "type")]
    pub type_: String,
    pub data: String,
    #[serde(rename = "mimeType")]
    pub mime_type: String,
}

impl PromptImage {
    pub fn new(data: impl Into<String>, mime_type: impl Into<String>) -> Self {
        PromptImage {
            type_: "image".to_string(),
            data: data.into(),
            mime_type: mime_type.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingBehavior {
    Steer,
    FollowUp,
}

/// The `prompt` command frame: `message` plus optional `images` and
/// `streamingBehavior`, serialized as one JSON line for the RPC stdin.
#[derive(Debug, Clone, Serialize)]
pub struct PromptCommand {
    #[serde(rename = "type")]
    pub type_: String,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PromptImage>,
    #[serde(rename = "streamingBehavior", skip_serializing_if = "Option::is_none")]
    pub streaming_behavior: Option<StreamingBehavior>,
}

impl PromptCommand {
    pub fn new(message: impl Into<String>) -> Self {
        PromptCommand {
            type_: "prompt".to_string(),
            message: message.into(),
            images: Vec::new(),
            streaming_behavior: None,
        }
    }

    pub fn with_image(mut self, data: impl Into<String>, mime_type: impl Into<String>) -> Self {
        self.images.push(PromptImage::new(data, mime_type));
        self
    }

    pub fn with_streaming_behavior(mut self, behavior: StreamingBehavior) -> Self {
        self.streaming_behavior = Some(behavior);
        self
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCost {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default)]
    pub cache_read: f64,
    #[serde(default)]
    pub cache_write: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub cost: ModelCost,
    #[serde(default)]
    pub context_window: u64,
    #[serde(default)]
    pub max_tokens: u64,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub input: Vec<String>,
    #[serde(default)]
    pub thinking_level_map: BTreeMap<String, Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsData {
    #[serde(default)]
    pub models: Vec<ModelInfo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesData {
    #[serde(default)]
    pub messages: Vec<AgentMessage>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    #[serde(default)]
    pub model: Option<ModelInfo>,
    #[serde(default)]
    pub thinking_level: Option<String>,
    #[serde(default)]
    pub is_streaming: Option<bool>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub session_name: Option<String>,
    #[serde(default)]
    pub session_actions: Option<SessionActions>,
    #[serde(default)]
    pub auto_compaction_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActions {
    #[serde(default)]
    pub queued_count: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    #[serde(default)]
    pub session_file: Option<String>,
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub tokens: Option<TokenCounts>,
    #[serde(default)]
    pub context_usage: Option<ContextUsage>,
    #[serde(default)]
    pub user_messages: u64,
    #[serde(default)]
    pub assistant_messages: u64,
    #[serde(default)]
    pub tool_calls: u64,
    #[serde(default)]
    pub tool_results: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default)]
    pub total: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsage {
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub context_window: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CommandsData {
    #[serde(default)]
    pub commands: Vec<CommandInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_frames_decode_typed_fields() {
        let frame = Frame::parse(
      r#"{"type":"response","command":"get_state","success":true,"data":{"model":{"provider":"p","id":"m","name":"M"}}}"#,
    )
    .unwrap();
        match frame {
            Frame::Response {
                command,
                success,
                data,
                ..
            } => {
                assert_eq!(command, "get_state");
                assert!(success);
                let state: SessionState = decode(&data).unwrap();
                assert_eq!(state.model.unwrap().name.as_deref(), Some("M"));
            }
            _ => panic!("expected response frame"),
        }
    }

    #[test]
    fn message_and_unknown_events_decode() {
        let message = Frame::parse(
      r#"{"type":"message_start","message":{"role":"assistant","content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"ok"}]}}"#,
    )
    .unwrap();
        match message {
            Frame::MessageStart { message } => {
                assert_eq!(message.role, "assistant");
                assert_eq!(message.blocks().len(), 2);
            }
            _ => panic!("expected message_start"),
        }
        assert!(matches!(
            Frame::parse(r#"{"type":"loop_update"}"#),
            Some(Frame::Other)
        ));
    }

    #[test]
    fn a_real_assistant_frame_yields_thinking_text_and_a_tool_call() {
        let frame = Frame::parse(
            r#"{"type":"message_start","message":{"role":"assistant","content":[{"type":"thinking","thinking":"thinking now"},{"type":"text","text":"Hello"},{"type":"toolCall","id":"call-1","name":"bash","arguments":{"script":"echo hi"}}],"api":"faux","provider":"faux","model":"faux-1","stopReason":"toolUse","timestamp":1}}"#,
        )
        .unwrap();
        let Frame::MessageStart { message } = frame else {
            panic!("expected message_start");
        };
        assert_eq!(message.blocks().len(), 3);
        let tools = crate::model::pending_tools(&message);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].id, "call-1");
        assert_eq!(tools[0].name, "bash");
    }

    #[test]
    fn real_turn_frames_decode_with_extra_fields() {
        assert!(matches!(
            Frame::parse(r#"{"type":"agent_end","messages":[]}"#),
            Some(Frame::AgentEnd)
        ));
        let update = Frame::parse(
      r#"{"type":"message_update","message":{"role":"assistant","content":[{"type":"text","text":"hi"}],"stopReason":"stop"},"assistantMessageEvent":{"type":"text_end"},"outputTokens":2}"#,
    )
    .unwrap();
        assert!(matches!(update, Frame::MessageUpdate { .. }));
        let start = Frame::parse(
      r#"{"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"ls"}}"#,
    )
    .unwrap();
        match start {
            Frame::ToolExecutionStart {
                tool_call_id,
                tool_name,
                ..
            } => {
                assert_eq!(tool_call_id, "t1");
                assert_eq!(tool_name, "bash");
            }
            _ => panic!("expected tool_execution_start"),
        }
        let end = Frame::parse(
      r#"{"type":"tool_execution_end","toolCallId":"t1","result":{"content":[{"type":"text","text":"ok"}]},"isError":false}"#,
    )
    .unwrap();
        match end {
            Frame::ToolExecutionEnd {
                tool_call_id,
                result,
                is_error,
            } => {
                assert_eq!(tool_call_id, "t1");
                assert!(!is_error);
                let output: ToolOutput = decode(&result).unwrap();
                assert_eq!(output.text(), "ok");
            }
            _ => panic!("expected tool_execution_end"),
        }
    }
}
