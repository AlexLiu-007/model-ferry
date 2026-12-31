//! 能力声明与入口 × 上游能力矩阵校验（不支持特性返回 `unsupported_capability`，不静默丢字段）。

use crate::error::ProtoError;
use crate::ir::{
    ChatRequest, ToolChoice, ANTHROPIC_MESSAGES, GEMINI_GENERATE_CONTENT, OPENAI_CHAT,
    OPENAI_RESPONSES,
};

/// 请求特性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Stream,
    Tools,
    Vision,
    Reasoning,
    SystemPrompt,
    MaxTokens,
    Stop,
    TopK,
}

impl Feature {
    /// 对应请求字段名（用于 `unsupported_capability` 的 `param`/消息）。
    pub fn field(self) -> &'static str {
        match self {
            Feature::Stream => "stream",
            Feature::Tools => "tools",
            Feature::Vision => "image",
            Feature::Reasoning => "thinking",
            Feature::SystemPrompt => "system",
            Feature::MaxTokens => "max_tokens",
            Feature::Stop => "stop",
            Feature::TopK => "top_k",
        }
    }
}

/// 协议能力集合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub stream: bool,
    pub tools: bool,
    pub vision: bool,
    pub reasoning: bool,
    pub system_prompt: bool,
    pub max_tokens: bool,
    pub stop: bool,
    pub top_k: bool,
}

impl Capabilities {
    pub const fn full() -> Self {
        Self {
            stream: true,
            tools: true,
            vision: true,
            reasoning: true,
            system_prompt: true,
            max_tokens: true,
            stop: true,
            top_k: true,
        }
    }

    /// OpenAI Chat 无原生 top_k 参数（显式报错而非静默丢弃）。
    pub const fn openai_chat() -> Self {
        Self {
            top_k: false,
            ..Self::full()
        }
    }

    /// OpenAI Responses 无原生 stop/top_k 参数（显式报错而非静默丢弃）。
    pub const fn responses() -> Self {
        Self {
            stop: false,
            top_k: false,
            ..Self::full()
        }
    }

    pub fn supports(&self, feature: Feature) -> bool {
        match feature {
            Feature::Stream => self.stream,
            Feature::Tools => self.tools,
            Feature::Vision => self.vision,
            Feature::Reasoning => self.reasoning,
            Feature::SystemPrompt => self.system_prompt,
            Feature::MaxTokens => self.max_tokens,
            Feature::Stop => self.stop,
            Feature::TopK => self.top_k,
        }
    }
}

/// 入口适配器能力声明。
pub fn entry_capabilities(protocol: &str) -> Option<Capabilities> {
    match protocol {
        OPENAI_CHAT => Some(Capabilities::openai_chat()),
        OPENAI_RESPONSES => Some(Capabilities::responses()),
        ANTHROPIC_MESSAGES | GEMINI_GENERATE_CONTENT => Some(Capabilities::full()),
        _ => None,
    }
}

/// 上游适配器能力声明。
pub fn upstream_capabilities(protocol: &str) -> Option<Capabilities> {
    match protocol {
        OPENAI_CHAT => Some(Capabilities::openai_chat()),
        OPENAI_RESPONSES => Some(Capabilities::responses()),
        ANTHROPIC_MESSAGES | GEMINI_GENERATE_CONTENT => Some(Capabilities::full()),
        _ => None,
    }
}

/// 请求实际使用到的特性列表（Feature + 字段名）。
pub fn required_features(request: &ChatRequest) -> Vec<(Feature, &'static str)> {
    let mut required = Vec::new();
    if request.stream {
        required.push((Feature::Stream, "stream"));
    }
    if !request.tools.is_empty() {
        required.push((Feature::Tools, "tools"));
    }
    if request.has_image() {
        required.push((Feature::Vision, "image"));
    }
    if request.has_thinking() {
        required.push((Feature::Reasoning, "thinking"));
    }
    if request
        .system
        .iter()
        .any(|block| !block.text.trim().is_empty())
    {
        required.push((Feature::SystemPrompt, "system"));
    }
    if request.max_tokens.is_some() {
        required.push((Feature::MaxTokens, "max_tokens"));
    }
    if !request.stop.is_empty() {
        required.push((Feature::Stop, "stop"));
    }
    if request.top_k.is_some() {
        required.push((Feature::TopK, "top_k"));
    }
    required
}

/// 校验「入口能力 ∩ 上游能力」覆盖请求所需特性；不满足返回 `UnsupportedCapability`。
pub fn check_request(
    request: &ChatRequest,
    entry_protocol: &str,
    upstream_protocol: &str,
) -> Result<(), ProtoError> {
    let entry = entry_capabilities(entry_protocol)
        .ok_or_else(|| ProtoError::UnknownProtocol(entry_protocol.to_owned()))?;
    let upstream = upstream_capabilities(upstream_protocol)
        .ok_or_else(|| ProtoError::UnknownProtocol(upstream_protocol.to_owned()))?;
    if let Some(field) = request.unsupported_tools.first() {
        return Err(ProtoError::unsupported_capability(
            field.clone(),
            upstream_protocol,
        ));
    }
    for (feature, field) in required_features(request) {
        if !entry.supports(feature) {
            return Err(ProtoError::unsupported_capability(field, entry_protocol));
        }
        if !upstream.supports(feature) {
            return Err(ProtoError::unsupported_capability(field, upstream_protocol));
        }
    }
    if upstream_protocol == ANTHROPIC_MESSAGES {
        let thinking_active = request
            .thinking
            .as_ref()
            .is_some_and(|thinking| thinking.enabled)
            && request.max_tokens.is_none_or(|limit| limit > 1024);
        let forced_tool_choice = matches!(
            request.tool_choice,
            Some(ToolChoice::Required | ToolChoice::Tool { .. })
        );
        if thinking_active && forced_tool_choice {
            return Err(ProtoError::unsupported_capability(
                "tool_choice",
                upstream_protocol,
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Message;
    use crate::ir::Role;

    #[test]
    fn responses_stop_is_rejected_explicitly() {
        let request = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            stop: vec!["END".to_owned()],
            ..ChatRequest::default()
        };
        let err = check_request(&request, OPENAI_CHAT, OPENAI_RESPONSES).unwrap_err();
        assert_eq!(
            err,
            ProtoError::UnsupportedCapability {
                field: "stop".to_owned(),
                protocol: OPENAI_RESPONSES.to_owned()
            }
        );
        assert!(check_request(&request, OPENAI_CHAT, OPENAI_CHAT).is_ok());
        assert!(check_request(&request, OPENAI_CHAT, ANTHROPIC_MESSAGES).is_ok());
    }

    #[test]
    fn unknown_protocol_is_reported() {
        let request = ChatRequest::default();
        assert_eq!(
            check_request(&request, "gemini", OPENAI_CHAT).unwrap_err(),
            ProtoError::UnknownProtocol("gemini".to_owned())
        );
    }
}
