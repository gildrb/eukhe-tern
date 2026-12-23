use serde::de::DeserializeOwned;
use serde::Deserialize;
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
    #[serde(other)]
    Other,
}

impl ContentBlock {
    pub fn text(&self) -> Option<String> {
        match self {
            ContentBlock::Text { text } => Some(text.clone()),
            ContentBlock::Thinking { thinking } => Some(thinking.clone()),
            ContentBlock::Reasoning { text } => Some(text.clone()),
            ContentBlock::Other => None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolOutput {
    #[serde(default)]
    pub content: Vec<ContentBlock>,
}

impl ToolOutput {
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter_map(ContentBlock::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActions {
    #[serde(default)]
    pub queued_count: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub tokens: Option<TokenCounts>,
    #[serde(default)]
    pub context_usage: Option<ContextUsage>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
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
