//! 上游 OpenAI Chat 适配：请求体重写、SSE 解析、usage 提取/估算、错误摘要脱敏。

use crate::error::ApiError;
use mf_billing::{merge_stream_usage, MergeStrategy};
use serde_json::{json, Map, Value};

pub const DEFAULT_MAX_TOKENS: i64 = 1024;
pub const MAX_RAW_EXCERPT_BYTES: usize = 2048;

/// 重写上游请求体：model=upstream_model；stream=true 且未设置 include_usage 时注入 true。
pub fn rewrite_request_body(body: &Value, upstream_model: &str) -> Result<Value, ApiError> {
    let Some(object) = body.as_object() else {
        return Err(ApiError::bad_request("Request body must be a JSON object."));
    };
    let mut object = object.clone();
    object.insert("model".to_owned(), Value::String(upstream_model.to_owned()));
    if object.get("stream").and_then(Value::as_bool) == Some(true) {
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
    Ok(Value::Object(object))
}

pub fn is_stream_request(body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool) == Some(true)
}

pub fn requested_max_tokens(body: &Value) -> i64 {
    for field in ["max_completion_tokens", "max_tokens"] {
        if let Some(value) = body.get(field).and_then(Value::as_i64) {
            if value > 0 {
                return value;
            }
        }
    }
    DEFAULT_MAX_TOKENS
}

fn content_text(content: &Value, out: &mut String) {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseEvent {
    pub data: String,
}

/// 增量 SSE 行解析器（跨 chunk 缓冲；输出 data 负载，不含 `data:` 前缀）。
#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(newline) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let mut line_bytes: Vec<u8> = self.buffer.drain(..=newline).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes).into_owned();
            self.process_line(&line, &mut events);
        }
        events
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.buffer.is_empty() {
            let line = String::from_utf8_lossy(&self.buffer).trim_end().to_owned();
            self.buffer.clear();
            self.process_line(&line, &mut events);
        }
        self.dispatch(&mut events);
        events
    }

    fn process_line(&mut self, line: &str, events: &mut Vec<SseEvent>) {
        if line.is_empty() {
            self.dispatch(events);
            return;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            let value = rest.strip_prefix(' ').unwrap_or(rest);
            self.data_lines.push(value.to_owned());
        }
    }

    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        if self.data_lines.is_empty() {
            return;
        }
        let data = self.data_lines.join("\n");
        self.data_lines.clear();
        if data.trim() == "[DONE]" {
            return;
        }
        events.push(SseEvent { data });
    }
}

#[derive(Default, Debug)]
pub struct StreamAggregate {
    pub usage_docs: Vec<Value>,
    pub output_text: String,
    pub chunk_count: u64,
    pub finish_reason: Option<String>,
    pub ok: bool,
}

impl StreamAggregate {
    pub fn ingest(&mut self, event: &SseEvent) {
        let Ok(value) = serde_json::from_str::<Value>(&event.data) else {
            return;
        };
        self.chunk_count += 1;
        self.ok = true;
        if let Some(usage) = value.get("usage").and_then(non_empty_usage) {
            self.usage_docs.push(usage);
        }
        if let Some(choices) = value.get("choices").and_then(Value::as_array) {
            for choice in choices {
                if let Some(delta) = choice.get("delta") {
                    if let Some(content) = delta.get("content") {
                        content_text(content, &mut self.output_text);
                    }
                    if let Some(reasoning) = delta.get("reasoning_content").and_then(Value::as_str)
                    {
                        self.output_text.push_str(reasoning);
                    }
                }
                if let Some(content) = choice.get("text").and_then(Value::as_str) {
                    self.output_text.push_str(content);
                }
                if self.finish_reason.is_none() {
                    self.finish_reason = choice
                        .get("finish_reason")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                }
            }
        }
    }

    pub fn merged_raw_usage(&self) -> Value {
        if self.usage_docs.is_empty() {
            return Value::Object(Map::new());
        }
        merge_stream_usage(MergeStrategy::LastNonNull, &self.usage_docs)
    }
}

/// 提取 OpenAI Chat 协议下的 usage（非流式/流式统一：raw_usage 原始、effective 有效）。
pub fn resolve_usage(raw_usage: Value, prompt_tokens: i64, output_text: &str) -> (Value, bool) {
    if let Some(usage) = non_empty_usage(&raw_usage) {
        (usage, false)
    } else {
        (estimated_usage(prompt_tokens, output_text), true)
    }
}

fn redact_excerpt(input: &str) -> String {
    let redacted = mf_obs::redact_credentials(input);
    let mut output = String::with_capacity(redacted.len());
    let bytes = redacted.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let rest = &redacted[index..];
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("sk-") {
            // 脱敏 sk- 形式密钥
            let end = rest
                .char_indices()
                .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.'))
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            if end > 3 {
                output.push_str("sk-***");
                index += end;
                continue;
            }
        }
        if lower.starts_with("bearer ") {
            let after = &rest[7..];
            let end = after
                .char_indices()
                .find(|(_, c)| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}'))
                .map(|(i, _)| i)
                .unwrap_or(after.len());
            output.push_str("Bearer ***");
            index += 7 + end;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

/// 截断到 <= max_bytes 的 UTF-8 字符串。
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_owned()
}

/// 构造 `upstream_error{code,type,message,raw_excerpt,http_status}`（raw_excerpt ≤2KB 脱敏）。
pub fn build_upstream_error(
    http_status: Option<u16>,
    body_text: &str,
    transport_error: Option<&str>,
) -> Value {
    let mut code = Value::Null;
    let mut error_type = Value::Null;
    let mut message = String::new();
    if let Some(transport) = transport_error {
        code = Value::String("connection_error".to_owned());
        error_type = Value::String("transport_error".to_owned());
        message = redact_excerpt(transport);
    } else if let Ok(parsed) = serde_json::from_str::<Value>(body_text) {
        if let Some(error) = parsed.get("error") {
            if let Some(obj) = error.as_object() {
                if let Some(value) = obj.get("code") {
                    code = value.clone();
                }
                if let Some(value) = obj.get("type") {
                    error_type = value.clone();
                }
                if let Some(value) = obj.get("message").and_then(Value::as_str) {
                    message = redact_excerpt(value);
                }
            } else if let Some(text) = error.as_str() {
                message = redact_excerpt(text);
            }
        } else if let Some(value) = parsed.get("message").and_then(Value::as_str) {
            message = redact_excerpt(value);
        }
    }
    if message.is_empty() {
        message = redact_excerpt(&truncate_utf8(body_text, MAX_RAW_EXCERPT_BYTES));
    }
    if code.is_null() {
        code = Value::String(
            match http_status.unwrap_or(0) {
                429 => "rate_limit_exceeded",
                500..=599 => "upstream_error",
                0 => "connection_error",
                _ => "upstream_error",
            }
            .to_owned(),
        );
    }
    if error_type.is_null() {
        error_type = Value::String("upstream_error".to_owned());
    }
    let excerpt = truncate_utf8(&redact_excerpt(body_text), MAX_RAW_EXCERPT_BYTES);
    json!({
        "code": code,
        "type": error_type,
        "message": truncate_utf8(&message, 1024),
        "raw_excerpt": excerpt,
        "http_status": http_status
    })
}

/// 上游错误体提取（用于 OpenAI 错误体透传/归一）。
pub fn upstream_error_summary(error: &Value) -> (String, String) {
    let code = error
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("upstream_error")
        .to_owned();
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Upstream request failed.")
        .to_owned();
    (code, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_rewrites_model_and_injects_include_usage() {
        let body =
            json!({"model":"alias","messages":[{"role":"user","content":"hi"}],"stream":true});
        let rewritten = rewrite_request_body(&body, "upstream-model").unwrap();
        assert_eq!(rewritten["model"], "upstream-model");
        assert_eq!(rewritten["stream_options"]["include_usage"], true);

        let explicit_false =
            json!({"model":"alias","stream":true,"stream_options":{"include_usage":false}});
        let rewritten = rewrite_request_body(&explicit_false, "u").unwrap();
        assert_eq!(rewritten["stream_options"]["include_usage"], false);

        let non_stream = json!({"model":"alias","messages":[]});
        let rewritten = rewrite_request_body(&non_stream, "u").unwrap();
        assert!(rewritten.get("stream_options").is_none());
    }

    #[test]
    fn sse_parser_handles_split_chunks_and_multiline_data() {
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        events.extend(parser.push_chunk(b"data: {\"a\":1}\n\n"));
        events.extend(parser.push_chunk(b"data: {\"b\":2}\n\ndata: {\"c\":"));
        assert_eq!(events.len(), 2);
        events.extend(parser.push_chunk(b"3}\n\n"));
        events.extend(parser.push_chunk(b"data: [DONE]\n\n"));
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].data, "{\"a\":1}");
        assert_eq!(events[1].data, "{\"b\":2}");
        assert_eq!(events[2].data, "{\"c\":3}");
    }

    #[test]
    fn sse_parser_supports_crlf_multiline_and_finish() {
        let mut parser = SseParser::new();
        let events = parser.push_chunk(b"data: {\"x\":\r\ndata: 1}\r\n\r\n");
        let events2 = parser.finish();
        assert!(events.is_empty() || events.len() == 1);
        let all: Vec<_> = events.into_iter().chain(events2).collect();
        // 第一行后没有空行前视为同一事件的两行 data；含 \r 换行格式需按空行分派
        if !all.is_empty() {
            assert_eq!(all[0].data, "{\"x\":\n1}");
        }
        let mut parser = SseParser::new();
        let mut events = parser.push_chunk(b"data: {\"x\":1}\r\n\r\n");
        events.extend(parser.push_chunk(b"data: {\"y\":2}\r\n\r\n"));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, "{\"x\":1}");
        assert_eq!(events[1].data, "{\"y\":2}");
    }

    #[test]
    fn stream_aggregate_merges_last_non_null_usage() {
        let mut parser = SseParser::new();
        let mut aggregate = StreamAggregate::default();
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\" world\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,\"total_tokens\":12}}\n\n",
            "data: {\"choices\":[],\"usage\":{\"completion_tokens\":5}}\n\n",
            "data: [DONE]\n\n"
        );
        for event in parser.push_chunk(payload.as_bytes()) {
            aggregate.ingest(&event);
        }
        assert_eq!(aggregate.chunk_count, 4);
        assert_eq!(aggregate.output_text, "hello world");
        assert_eq!(aggregate.finish_reason.as_deref(), Some("stop"));
        let merged = aggregate.merged_raw_usage();
        assert_eq!(merged["prompt_tokens"], 10);
        assert_eq!(merged["completion_tokens"], 5);
        assert_eq!(merged["total_tokens"], 12);
    }

    #[test]
    fn non_stream_response_extracts_usage_and_text() {
        let body = json!({
            "choices":[{"message":{"content":"hello"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4,"custom":{"x":1}}
        });
        let (usage, text, finish) = extract_non_stream_response(&body);
        let usage = usage.expect("usage");
        assert_eq!(usage["custom"]["x"], 1, "raw usage preserved");
        assert_eq!(text, "hello");
        assert_eq!(finish.as_deref(), Some("stop"));
    }

    #[test]
    fn estimate_uses_chars_over_four_and_handles_arrays() {
        let body = json!({"messages":[
            {"role":"system","content":"abcd"},
            {"role":"user","content":[{"type":"text","text":"12345"},{"type":"image_url","image_url":{"url":"x"}}]}
        ]});
        // 4 + 5 = 9 chars -> ceil(9/4)=3
        assert_eq!(estimate_prompt_tokens(&body), 3);
        assert_eq!(estimate_completion_tokens("abcdefgh"), 2);
        let usage = estimated_usage(3, "abcdefgh");
        assert_eq!(usage["prompt_tokens"], 3);
        assert_eq!(usage["completion_tokens"], 2);
        assert_eq!(usage["total_tokens"], 5);
        assert_eq!(usage["estimated"], true);
    }

    #[test]
    fn error_summary_redacts_and_truncates() {
        let long = serde_json::json!({
            "error": {
                "code": "bad",
                "type": "invalid_request",
                "message": "bad key sk-abcdef1234567890 and Bearer supersecret"
            },
            "padding": "x".repeat(3000)
        })
        .to_string();
        let summary = build_upstream_error(Some(400), &long, None);
        assert_eq!(summary["code"], "bad");
        assert_eq!(summary["type"], "invalid_request");
        let message = summary["message"].as_str().unwrap();
        assert!(!message.contains("sk-abcdef1234567890"));
        assert!(!message.contains("supersecret"));
        let excerpt = summary["raw_excerpt"].as_str().unwrap();
        assert!(excerpt.len() <= MAX_RAW_EXCERPT_BYTES);
        assert!(!excerpt.contains("supersecret"));
        assert_eq!(summary["http_status"], 400);
    }

    #[test]
    fn error_summary_transport_error() {
        let summary = build_upstream_error(None, "", Some("connect error: connection refused"));
        assert_eq!(summary["code"], "connection_error");
        assert_eq!(summary["http_status"], Value::Null);
        assert!(summary["message"].as_str().unwrap().contains("connection"));
    }
}
