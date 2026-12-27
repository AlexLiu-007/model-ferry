//! 统一内部表示（IR）：请求、消息/内容块、响应、流式事件、usage 映射辅助。

use crate::error::ProtocolError;
use serde_json::{json, Map, Value};

pub const OPENAI_CHAT: &str = "openai_chat";
pub const OPENAI_RESPONSES: &str = "openai_responses";
pub const ANTHROPIC_MESSAGES: &str = "anthropic_messages";
pub const IMPLEMENTED_PROTOCOLS: [&str; 3] = [OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES];

/// 消息角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    Developer,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::Developer => "developer",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }

    pub fn from_openai(raw: &str) -> Option<Self> {
        match raw {
            "system" => Some(Role::System),
            "developer" => Some(Role::Developer),
            "user" => Some(Role::User),
            "assistant" => Some(Role::Assistant),
            "tool" | "function" => Some(Role::Tool),
            _ => None,
        }
    }
}

/// 统一内容块。
#[derive(Clone, Debug, PartialEq)]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Image {
        url: String,
        detail: Option<String>,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
    Thinking {
        thinking: String,
        signature: Option<String>,
    },
}

impl ContentBlock {
    pub fn text(text: impl Into<String>) -> Self {
        ContentBlock::Text { text: text.into() }
    }

    pub fn tool_use(id: impl Into<String>, name: impl Into<String>, input: Value) -> Self {
        ContentBlock::ToolUse {
            id: id.into(),
            name: name.into(),
            input,
        }
    }

    pub fn tool_result(
        tool_use_id: impl Into<String>,
        content: impl Into<String>,
        is_error: bool,
    ) -> Self {
        ContentBlock::ToolResult {
            tool_use_id: tool_use_id.into(),
            content: content.into(),
            is_error,
        }
    }
}

/// 消息。
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl Message {
    pub fn new(role: Role, content: Vec<ContentBlock>) -> Self {
        Self { role, content }
    }

    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            content: vec![ContentBlock::text(text)],
        }
    }

    pub fn text_content(&self) -> String {
        let mut text = String::new();
        for block in &self.content {
            if let ContentBlock::Text { text: part } = block {
                text.push_str(part);
            }
        }
        text
    }
}

/// 工具定义（参数为 JSON Schema）。
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: Option<String>,
    pub parameters: Value,
}

/// 工具选择策略。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolChoice {
    Auto,
    None,
    Required,
    Tool { name: String },
}

/// 思考/推理配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThinkingConfig {
    pub enabled: bool,
    pub effort: Option<String>,
    pub budget_tokens: Option<i64>,
}

impl ThinkingConfig {
    pub fn from_effort(effort: impl Into<String>) -> Self {
        Self {
            enabled: true,
            effort: Some(effort.into()),
            budget_tokens: None,
        }
    }

    pub fn from_budget(budget_tokens: i64) -> Self {
        Self {
            enabled: true,
            effort: None,
            budget_tokens: Some(budget_tokens),
        }
    }

    pub fn disabled() -> Self {
        Self {
            enabled: false,
            effort: None,
            budget_tokens: None,
        }
    }

    /// 目标 effort（最终下发档位）：保留模型所选五档 low/medium/high/xhigh/max；
    /// 仅 minimal→low、ultra→max、未知值→high。budget 按入口归一语义回推，未指定默认 high。
    pub fn effective_effort(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        if let Some(effort) = self
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
        {
            return Some(normalize_final_effort(effort).to_owned());
        }
        match self.budget_tokens {
            Some(budget) => Some(budget_to_effort(budget).to_owned()),
            None => Some("high".to_owned()),
        }
    }

    /// Anthropic thinking 预算（low=1024、medium=2048、high=4096、xhigh=8192、max=16384）。
    pub fn effective_budget(&self) -> Option<i64> {
        if !self.enabled {
            return None;
        }
        if let Some(budget) = self.budget_tokens.filter(|b| *b > 0) {
            return Some(budget);
        }
        match self
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
        {
            Some(effort) => Some(effort_to_budget(effort)),
            None => Some(effort_to_budget("high")),
        }
    }
}

/// ADR-008 §2.2.2 入口请求 effort 固定映射：minimal→low、low→low、medium→high、
/// high→high、xhigh→high、max→max、ultra→max；未知值回退 high。
pub fn normalize_effort(effort: &str) -> &'static str {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => "low",
        "medium" | "high" | "xhigh" => "high",
        "max" | "ultra" => "max",
        _ => "high",
    }
}

/// 模型最终所选档位的下游归一：保留五档 low/medium/high/xhigh/max；仅做别名/未知兜底。
fn normalize_final_effort(effort: &str) -> &'static str {
    match effort.trim().to_ascii_lowercase().as_str() {
        "minimal" | "low" => "low",
        "medium" => "medium",
        "high" => "high",
        "xhigh" => "xhigh",
        "max" | "ultra" => "max",
        _ => "high",
    }
}

/// 最终 effort → Anthropic thinking 预算：low=1024、medium=2048、high=4096、xhigh=8192、
/// max=16384（minimal→low、ultra→max、未知→high）。
pub fn effort_to_budget(effort: &str) -> i64 {
    match normalize_final_effort(effort) {
        "low" => 1024,
        "medium" => 2048,
        "xhigh" => 8192,
        "max" => 16384,
        _ => 4096,
    }
}

/// 入口 Anthropic thinking 预算 → 请求侧归一 effort：≤1024→low、≤4096→high、>4096→max。
/// 仅用于入口请求归一语义（最终模型档位下发见 `ThinkingConfig::effective_effort`）。
pub fn budget_to_effort(budget: i64) -> &'static str {
    if budget <= 1024 {
        "low"
    } else if budget <= 4096 {
        "high"
    } else {
        "max"
    }
}

/// 统一请求（入口协议解析结果 / 上游请求构造输入）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChatRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub tools: Vec<Tool>,
    pub tool_choice: Option<ToolChoice>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<i64>,
    pub stop: Vec<String>,
    pub stream: bool,
    pub thinking: Option<ThinkingConfig>,
    pub extra: Map<String, Value>,
}

impl ChatRequest {
    /// 估算用 prompt 文本（system + 消息文本/工具参数/工具结果）。
    pub fn prompt_text(&self) -> String {
        let mut text = String::new();
        if let Some(system) = &self.system {
            text.push_str(system);
        }
        for message in &self.messages {
            for block in &message.content {
                match block {
                    ContentBlock::Text { text: part } => text.push_str(part),
                    ContentBlock::ToolUse { input, .. } => {
                        text.push_str(&arguments_to_string(input))
                    }
                    ContentBlock::ToolResult { content, .. } => text.push_str(content),
                    ContentBlock::Thinking { thinking, .. } => text.push_str(thinking),
                    ContentBlock::Image { .. } => {}
                }
            }
        }
        text
    }

    pub fn has_image(&self) -> bool {
        self.messages.iter().any(|message| {
            message
                .content
                .iter()
                .any(|block| matches!(block, ContentBlock::Image { .. }))
        })
    }

    pub fn has_thinking(&self) -> bool {
        self.thinking
            .as_ref()
            .is_some_and(|thinking| thinking.enabled)
    }
}

/// 统一结束原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Unknown(String),
}

impl FinishReason {
    pub fn from_openai(raw: &str) -> Self {
        match raw {
            "stop" => FinishReason::Stop,
            "length" => FinishReason::Length,
            "tool_calls" | "function_call" => FinishReason::ToolCalls,
            "content_filter" => FinishReason::ContentFilter,
            other => FinishReason::Unknown(other.to_owned()),
        }
    }

    pub fn to_openai(&self) -> String {
        match self {
            FinishReason::Stop => "stop".to_owned(),
            FinishReason::Length => "length".to_owned(),
            FinishReason::ToolCalls => "tool_calls".to_owned(),
            FinishReason::ContentFilter => "content_filter".to_owned(),
            FinishReason::Unknown(other) => {
                if other.trim().is_empty() {
                    "stop".to_owned()
                } else {
                    other.clone()
                }
            }
        }
    }

    pub fn from_anthropic(raw: &str) -> Self {
        match raw {
            "end_turn" | "stop_sequence" | "pause_turn" => FinishReason::Stop,
            "max_tokens" => FinishReason::Length,
            "tool_use" => FinishReason::ToolCalls,
            "refusal" => FinishReason::ContentFilter,
            other => FinishReason::Unknown(other.to_owned()),
        }
    }

    pub fn to_anthropic(&self) -> String {
        match self {
            FinishReason::Stop => "end_turn".to_owned(),
            FinishReason::Length => "max_tokens".to_owned(),
            FinishReason::ToolCalls => "tool_use".to_owned(),
            FinishReason::ContentFilter => "refusal".to_owned(),
            FinishReason::Unknown(other) => {
                if other.trim().is_empty() {
                    "end_turn".to_owned()
                } else {
                    other.clone()
                }
            }
        }
    }
}

/// 统一响应（上游响应解析结果 / 入口响应渲染输入）。
#[derive(Clone, Debug, PartialEq)]
pub struct ChatResponse {
    pub id: String,
    pub model: String,
    pub content: Vec<ContentBlock>,
    pub finish_reason: FinishReason,
    /// 上游原始 usage JSON（翻译前捕获，不裁剪；无 usage 时为 `{}`）。
    pub usage_raw: Value,
}

impl ChatResponse {
    /// 可见输出文本（Text 块拼接；不含 thinking/tool）。
    pub fn output_text(&self) -> String {
        let mut text = String::new();
        for block in &self.content {
            if let ContentBlock::Text { text: part } = block {
                text.push_str(part);
            }
        }
        text
    }

    pub fn has_tool_use(&self) -> bool {
        self.content
            .iter()
            .any(|block| matches!(block, ContentBlock::ToolUse { .. }))
    }
}

/// 统一流式事件。
#[derive(Clone, Debug, PartialEq)]
pub enum StreamEvent {
    MessageStart {
        id: String,
        model: String,
    },
    ContentDelta {
        text: String,
    },
    ThinkingDelta {
        thinking: String,
    },
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    /// 上游原始 usage JSON（流式可多次出现，调用方按 last_non_null 合并）。
    Usage(Value),
    MessageStop {
        finish_reason: Option<FinishReason>,
    },
    Error(ProtocolError),
}

/// 解析工具参数 JSON 字符串；非法 JSON 保留原字符串避免丢数据。
pub fn parse_tool_arguments(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_str(trimmed).unwrap_or_else(|_| Value::String(raw.to_owned()))
}

/// 工具参数值 → 字符串（字符串原样，其余序列化为 JSON）。
pub fn arguments_to_string(input: &Value) -> String {
    match input {
        Value::String(raw) => raw.clone(),
        other => other.to_string(),
    }
}

pub fn raw_usage_is_empty(raw: &Value) -> bool {
    match raw {
        Value::Null => true,
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// 流式 usage 原始 JSON 合并（last-non-null，对象递归合并；数值后到者覆盖）。
pub fn merge_usage_docs(base: &Value, next: &Value) -> Value {
    match (base, next) {
        (_, Value::Null) => base.clone(),
        (Value::Object(base_map), Value::Object(next_map)) => {
            let mut merged = base_map.clone();
            for (key, value) in next_map {
                if value.is_null() {
                    continue;
                }
                let combined = match merged.remove(key) {
                    Some(existing) => merge_usage_docs(&existing, value),
                    None => value.clone(),
                };
                merged.insert(key.clone(), combined);
            }
            Value::Object(merged)
        }
        (_, other) => other.clone(),
    }
}

pub fn non_empty_usage(value: &Value) -> Option<Value> {
    match value {
        Value::Object(map) if !map.is_empty() => Some(value.clone()),
        _ => None,
    }
}

pub fn raw_usage_or_empty(raw: Option<&Value>) -> Value {
    match raw {
        Some(value) if !raw_usage_is_empty(value) => value.clone(),
        _ => Value::Object(Map::new()),
    }
}

pub fn usage_prompt_tokens(raw: &Value) -> i64 {
    raw.get("prompt_tokens")
        .or_else(|| raw.get("input_tokens"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0)
}

pub fn usage_completion_tokens(raw: &Value) -> i64 {
    raw.get("completion_tokens")
        .or_else(|| raw.get("output_tokens"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0)
}

/// 把上游原始 usage 映射为入口协议展示用 usage 形状（计费仍使用原始 usage）。
pub fn map_usage_for(protocol: &str, raw: &Value) -> Value {
    if raw_usage_is_empty(raw) {
        return Value::Null;
    }
    let prompt = usage_prompt_tokens(raw);
    let completion = usage_completion_tokens(raw);
    let total = raw
        .get("total_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(prompt + completion);
    let mut out = Map::new();
    match protocol {
        OPENAI_RESPONSES => {
            out.insert("input_tokens".to_owned(), json!(prompt));
            out.insert("output_tokens".to_owned(), json!(completion));
            out.insert("total_tokens".to_owned(), json!(total));
            if let Some(details) = raw
                .get("input_tokens_details")
                .or_else(|| raw.get("prompt_tokens_details"))
            {
                out.insert("input_tokens_details".to_owned(), details.clone());
            }
            if let Some(details) = raw
                .get("output_tokens_details")
                .or_else(|| raw.get("completion_tokens_details"))
            {
                out.insert("output_tokens_details".to_owned(), details.clone());
            }
        }
        ANTHROPIC_MESSAGES => {
            out.insert("input_tokens".to_owned(), json!(prompt));
            out.insert("output_tokens".to_owned(), json!(completion));
            for key in [
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
                "cache_creation",
                "service_tier",
            ] {
                if let Some(value) = raw.get(key) {
                    out.insert(key.to_owned(), value.clone());
                }
            }
        }
        _ => {
            out.insert("prompt_tokens".to_owned(), json!(prompt));
            out.insert("completion_tokens".to_owned(), json!(completion));
            out.insert("total_tokens".to_owned(), json!(total));
            for key in ["prompt_tokens_details", "completion_tokens_details"] {
                if let Some(value) = raw.get(key) {
                    out.insert(key.to_owned(), value.clone());
                }
            }
        }
    }
    Value::Object(out)
}

/// 数字/字符串数组等通用「取文本片段」辅助（content 为字符串或 parts 数组）。
pub fn extract_text_fragments(content: &Value, out: &mut String) {
    match content {
        Value::String(text) => out.push_str(text),
        Value::Array(parts) => {
            for part in parts {
                match part {
                    Value::String(text) => out.push_str(text),
                    Value::Object(object) => {
                        if let Some(text) = object.get("text").and_then(Value::as_str) {
                            out.push_str(text);
                        }
                    }
                    _ => {}
                }
            }
        }
        Value::Object(object) => {
            if let Some(text) = object.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_mapping_follows_adr_008() {
        for (raw, expected) in [
            ("minimal", "low"),
            ("low", "low"),
            ("medium", "high"),
            ("high", "high"),
            ("xhigh", "high"),
            ("max", "max"),
            ("ultra", "max"),
            ("unknown", "high"),
            (" Medium ", "high"),
        ] {
            assert_eq!(normalize_effort(raw), expected, "{raw}");
        }
        assert_eq!(effort_to_budget("low"), 1024);
        assert_eq!(effort_to_budget("medium"), 2048);
        assert_eq!(effort_to_budget("high"), 4096);
        assert_eq!(effort_to_budget("xhigh"), 8192);
        assert_eq!(effort_to_budget("max"), 16384);
        assert_eq!(effort_to_budget("minimal"), 1024);
        assert_eq!(effort_to_budget("ultra"), 16384);
        assert_eq!(effort_to_budget("unknown"), 4096);
        assert_eq!(budget_to_effort(0), "low");
        assert_eq!(budget_to_effort(1024), "low");
        assert_eq!(budget_to_effort(1025), "high");
        assert_eq!(budget_to_effort(2048), "high");
        assert_eq!(budget_to_effort(4096), "high");
        assert_eq!(budget_to_effort(4097), "max");
        assert_eq!(budget_to_effort(16384), "max");
        assert_eq!(
            ThinkingConfig::from_effort("medium").effective_budget(),
            Some(2048)
        );
        assert_eq!(
            ThinkingConfig::from_effort("xhigh").effective_budget(),
            Some(8192)
        );
        assert_eq!(
            ThinkingConfig::from_budget(4096)
                .effective_effort()
                .as_deref(),
            Some("high")
        );
        for (raw, expected) in [
            ("minimal", "low"),
            ("low", "low"),
            ("medium", "medium"),
            ("high", "high"),
            ("xhigh", "xhigh"),
            ("max", "max"),
            ("ultra", "max"),
            ("unknown", "high"),
        ] {
            assert_eq!(
                ThinkingConfig::from_effort(raw)
                    .effective_effort()
                    .as_deref(),
                Some(expected),
                "{raw}"
            );
        }
    }
}
