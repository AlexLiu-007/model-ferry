//! 上游协议白名单与展示标签（REQ-040）：路由目标 `protocols`、渠道 `protocol_base_urls`、
//! 协议模板（usage_mappings.protocol_code）与试算 `protocol` 共用同一份协议清单。
//! REQ-048：用量映射模板只维护 7 个官方标准协议，厂商协议按 [`mapping_protocol_code`] 回退。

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

/// 用量映射模板只维护的 7 个官方标准协议（REQ-048 D1）。
pub const STANDARD_MAPPING_PROTOCOLS: [&str; 7] = [
    "openai_chat",
    "openai_responses",
    "anthropic_messages",
    "gemini_generate_content",
    "bedrock_converse",
    "openai_images",
    "openai_audio",
];

pub fn protocol_is_valid(code: &str) -> bool {
    PROTOCOL_CODES.contains(&code)
}

/// 协议是否为 7 个官方标准映射协议之一。
pub fn standard_mapping_protocol_is_valid(code: &str) -> bool {
    STANDARD_MAPPING_PROTOCOLS.contains(&code)
}

/// 厂商协议 → 官方标准映射协议回退表（REQ-048 D2）。
/// 7 个标准协议映射自身；未列出的厂商协议回退到对应标准模板；未知协议返回 None。
pub fn mapping_protocol_code(code: &str) -> Option<&'static str> {
    match code {
        "openai_chat" | "deepseek_chat" | "moonshot_chat" | "dashscope_chat" | "ark_chat"
        | "zhipu_chat" | "minimax_chat" | "openrouter_chat" | "xai_chat" => Some("openai_chat"),
        "openai_responses" | "openai_realtime" => Some("openai_responses"),
        "anthropic_messages" | "moonshot_messages" | "minimax_messages" => {
            Some("anthropic_messages")
        }
        "gemini_generate_content" | "ark_video" => Some("gemini_generate_content"),
        "bedrock_converse" => Some("bedrock_converse"),
        "openai_images" | "ark_images" => Some("openai_images"),
        "openai_audio" => Some("openai_audio"),
        _ => None,
    }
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

    #[test]
    fn standard_mapping_protocols_are_seven_valid_unique_protocols() {
        let unique: HashSet<&str> = STANDARD_MAPPING_PROTOCOLS.into_iter().collect();
        assert_eq!(unique.len(), 7);
        assert_eq!(STANDARD_MAPPING_PROTOCOLS.len(), 7);
        for code in STANDARD_MAPPING_PROTOCOLS {
            assert!(protocol_is_valid(code), "unknown standard protocol {code}");
            assert!(standard_mapping_protocol_is_valid(code));
            assert_eq!(mapping_protocol_code(code), Some(code));
        }
        assert!(!standard_mapping_protocol_is_valid("deepseek_chat"));
    }

    #[test]
    fn vendor_protocols_fall_back_to_standard_mapping_protocols() {
        for code in [
            "deepseek_chat",
            "moonshot_chat",
            "dashscope_chat",
            "ark_chat",
            "zhipu_chat",
            "minimax_chat",
            "openrouter_chat",
            "xai_chat",
        ] {
            assert_eq!(mapping_protocol_code(code), Some("openai_chat"), "{code}");
        }
        assert_eq!(
            mapping_protocol_code("openai_realtime"),
            Some("openai_responses")
        );
        for code in ["moonshot_messages", "minimax_messages"] {
            assert_eq!(
                mapping_protocol_code(code),
                Some("anthropic_messages"),
                "{code}"
            );
        }
        assert_eq!(mapping_protocol_code("ark_images"), Some("openai_images"));
        assert_eq!(
            mapping_protocol_code("ark_video"),
            Some("gemini_generate_content")
        );
        assert_eq!(mapping_protocol_code("unknown"), None);
        assert_eq!(mapping_protocol_code(""), None);

        // 20 个白名单协议全部有标准回退目标，且目标属于 7 标准协议。
        for code in PROTOCOL_CODES {
            let mapped = mapping_protocol_code(code).expect(code);
            assert!(standard_mapping_protocol_is_valid(mapped), "{code}");
        }
    }
}
