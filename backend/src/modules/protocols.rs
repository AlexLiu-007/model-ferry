//! 上游协议白名单与展示标签（REQ-040）：路由目标 `protocols`、渠道 `protocol_base_urls`、
//! 协议模板（usage_mappings.protocol_code）与试算 `protocol` 共用同一份协议清单。

pub const DEFAULT_PROTOCOL: &str = "openai_chat";

pub const PROTOCOL_CODES: [&str; 20] = [
    "openai_chat",
    "openai_responses",
    "openai_realtime",
    "openai_images",
    "openai_audio",
    "anthropic_messages",
    "gemini_generate_content",
    "bedrock_converse",
    "deepseek_chat",
    "moonshot_chat",
    "moonshot_messages",
    "dashscope_chat",
    "ark_chat",
    "ark_images",
    "ark_video",
    "zhipu_chat",
    "minimax_chat",
    "minimax_messages",
    "openrouter_chat",
    "xai_chat",
];

pub fn protocol_is_valid(code: &str) -> bool {
    PROTOCOL_CODES.contains(&code)
}

pub fn protocol_label(code: &str) -> &'static str {
    match code {
        "openai_chat" => "OpenAI Chat",
        "openai_responses" => "OpenAI Responses",
        "openai_realtime" => "OpenAI Realtime",
        "openai_images" => "OpenAI Images",
        "openai_audio" => "OpenAI Audio",
        "anthropic_messages" => "Anthropic Messages",
        "gemini_generate_content" => "Gemini generateContent",
        "bedrock_converse" => "AWS Bedrock Converse",
        "deepseek_chat" => "DeepSeek Chat",
        "moonshot_chat" => "Kimi Chat",
        "moonshot_messages" => "Kimi Messages",
        "dashscope_chat" => "Qwen DashScope",
        "ark_chat" => "火山方舟 Chat",
        "ark_images" => "Seedream 图片",
        "ark_video" => "视频",
        "zhipu_chat" => "智谱 GLM",
        "minimax_chat" => "MiniMax Chat",
        "minimax_messages" => "MiniMax Messages",
        "openrouter_chat" => "OpenRouter",
        "xai_chat" => "xAI Grok",
        _ => "未知协议",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn protocol_catalog_is_unique_and_whitelist_checked() {
        let unique: HashSet<&str> = PROTOCOL_CODES.into_iter().collect();
        assert_eq!(unique.len(), PROTOCOL_CODES.len());
        assert_eq!(PROTOCOL_CODES.len(), 20);
        assert!(protocol_is_valid(DEFAULT_PROTOCOL));
        assert!(protocol_is_valid("anthropic_messages"));
        assert!(protocol_is_valid("ark_video"));
        assert!(!protocol_is_valid(""));
        assert!(!protocol_is_valid("openai"));
        assert!(!protocol_is_valid("OPENAI_CHAT"));
        assert_eq!(protocol_label("openai_chat"), "OpenAI Chat");
        assert_eq!(protocol_label("unknown"), "未知协议");
    }
}
