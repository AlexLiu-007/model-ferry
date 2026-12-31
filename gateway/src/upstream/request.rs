//! 上游 OpenAI Chat 适配：请求体重写、prompt 估算、非流式响应提取。

use crate::api::error::ApiError;
use serde_json::{json, Map, Value};

pub const DEFAULT_MAX_TOKENS: i64 = 1024;

/// 重写上游请求体：model=upstream_model；stream=true 且未设置 include_usage 时注入 true。
pub fn rewrite_request_body(body: &Value, upstream_model: &str) -> Result<Value, ApiError> {
    rewrite_passthrough_request("openai_chat", body, upstream_model)
}

/// 透传模式请求体重写：仅重写 `model`（保留未知字段）；
/// `openai_chat` 流式未显式关闭 `include_usage` 时注入 `stream_options.include_usage=true`。
pub fn rewrite_passthrough_request(
    protocol: &str,
    body: &Value,
    upstream_model: &str,
) -> Result<Value, ApiError> {
    let Some(object) = body.as_object() else {
        return Err(ApiError::bad_request("Request body must be a JSON object."));
    };
    let mut object = object.clone();
    object.insert("model".to_owned(), Value::String(upstream_model.to_owned()));
    if protocol == "openai_chat" && object.get("stream").and_then(Value::as_bool) == Some(true) {
        let options = object
            .entry("stream_options".to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(options_obj) = options.as_object_mut() {
            let include_usage_missing =
                matches!(options_obj.get("include_usage"), None | Some(Value::Null));
            if include_usage_missing {
                options_obj.insert("include_usage".to_owned(), Value::Bool(true));
            }
        } else {
            *options = json!({"include_usage": true});
        }
    }
    // Gemini 原生请求的模型在 URL 路径、流式由 :streamGenerateContent 决定，请求体不携带这两个字段。
    if protocol == "gemini_generate_content" {
        object.remove("model");
        object.remove("stream");
    }
    Ok(Value::Object(object))
}

pub fn is_stream_request(body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool) == Some(true)
}

pub fn requested_max_tokens(body: &Value) -> i64 {
    for field in ["max_completion_tokens", "max_output_tokens", "max_tokens"] {
        if let Some(value) = body.get(field).and_then(Value::as_i64) {
            if value > 0 {
                return value;
            }
        }
    }
    if let Some(value) = body
        .pointer("/generationConfig/maxOutputTokens")
        .and_then(Value::as_i64)
    {
        if value > 0 {
            return value;
        }
    }
    DEFAULT_MAX_TOKENS
}

pub(crate) fn content_text(content: &Value, out: &mut String) {
    match content {
        Value::String(text) => out.push_str(text),
        Value::Array(parts) => {
            for part in parts {
                match part {
                    Value::String(text) => out.push_str(text),
                    Value::Object(obj) => {
                        if let Some(text) = obj.get("text").and_then(Value::as_str) {
                            out.push_str(text);
                        }
                    }
                    _ => {}
                }
            }
        }
        Value::Object(obj) => {
            if let Some(text) = obj.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
        _ => {}
    }
}

/// 估算请求 prompt 文本（messages 内容 / prompt 字段拼接）。
pub fn request_prompt_text(body: &Value) -> String {
    let mut text = String::new();
    if let Some(messages) = body.get("messages").and_then(Value::as_array) {
        for message in messages {
            if let Some(content) = message.get("content") {
                content_text(content, &mut text);
            }
            if let Some(tool_calls) = message.get("tool_calls").and_then(Value::as_array) {
                for call in tool_calls {
                    if let Some(function) = call.get("function") {
                        if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                            text.push_str(arguments);
                        }
                    }
                }
            }
        }
    }
    if let Some(prompt) = body.get("prompt") {
        content_text(prompt, &mut text);
    }
    if let Some(system) = body.get("system") {
        content_text(system, &mut text);
    }
    if let Some(instructions) = body.get("instructions") {
        content_text(instructions, &mut text);
    }
    if let Some(input) = body.get("input") {
        if let Some(items) = input.as_array() {
            for item in items {
                if let Some(content) = item.get("content") {
                    content_text(content, &mut text);
                } else if let Some(input_item) = item.get("input") {
                    content_text(input_item, &mut text);
                } else {
                    content_text(item, &mut text);
                }
            }
        } else {
            content_text(input, &mut text);
        }
    }
    if let Some(contents) = body.get("contents").and_then(Value::as_array) {
        for content in contents {
            if let Some(parts) = content.get("parts").and_then(Value::as_array) {
                for part in parts {
                    if let Some(part_text) = part.get("text").and_then(Value::as_str) {
                        text.push_str(part_text);
                    }
                }
            }
        }
    }
    if let Some(system) = body.get("systemInstruction") {
        if let Some(parts) = system.get("parts").and_then(Value::as_array) {
            for part in parts {
                if let Some(part_text) = part.get("text").and_then(Value::as_str) {
                    text.push_str(part_text);
                }
            }
        }
    }
    text
}

/// 字符/4 向上取整估算 tokens。
pub fn estimate_tokens_for_text(text: &str) -> i64 {
    let chars = text.chars().count() as i64;
    if chars <= 0 {
        0
    } else {
        (chars + 3) / 4
    }
}

pub fn estimate_prompt_tokens(body: &Value) -> i64 {
    estimate_tokens_for_text(&request_prompt_text(body))
}

pub fn estimate_completion_tokens(text: &str) -> i64 {
    estimate_tokens_for_text(text)
}

/// 估算 usage（与 OpenAI Chat 形状一致，estimated=true 由调用方标记）。
pub fn estimated_usage(prompt_tokens: i64, completion_text: &str) -> Value {
    let completion_tokens = estimate_completion_tokens(completion_text);
    json!({
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": prompt_tokens + completion_tokens,
        "estimated": true
    })
}

/// 响应中是否含非空 usage 对象。
pub fn non_empty_usage(value: &Value) -> Option<Value> {
    value
        .as_object()
        .filter(|obj| !obj.is_empty())
        .map(|_| value.clone())
}

/// 从非流式响应 JSON 提取 usage 与输出文本。
pub fn extract_non_stream_response(body: &Value) -> (Option<Value>, String, Option<String>) {
    let usage = body.get("usage").and_then(non_empty_usage);
    let mut text = String::new();
    let mut finish_reason = None;
    if let Some(choices) = body.get("choices").and_then(Value::as_array) {
        for choice in choices {
            if let Some(message) = choice.get("message") {
                if let Some(content) = message.get("content") {
                    content_text(content, &mut text);
                }
                if let Some(reasoning) = message.get("reasoning_content").and_then(Value::as_str) {
                    text.push_str(reasoning);
                }
            }
            if let Some(choice_text) = choice.get("text").and_then(Value::as_str) {
                text.push_str(choice_text);
            }
            if finish_reason.is_none() {
                finish_reason = choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
        }
    }
    (usage, text, finish_reason)
}
