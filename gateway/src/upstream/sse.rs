//! 流式 SSE 增量解析、usage 合并与有效 usage 解析。

use super::request::{content_text, estimated_usage, non_empty_usage};
use mf_billing::{merge_stream_usage, MergeStrategy};
use mf_proto::ir::StreamEvent;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseEvent {
    pub data: String,
}

/// 单条 SSE 事件 data 负载上限（1 MiB）与跨 chunk 缓冲上限（4 MiB），防止异常上游把内存放大。
pub const MAX_SSE_EVENT_BYTES: usize = 1024 * 1024;
pub const MAX_SSE_BUFFER_BYTES: usize = 4 * 1024 * 1024;

/// 增量 SSE 行解析器（跨 chunk 缓冲；输出 data 负载，不含 `data:` 前缀）。
/// 使用游标扫描 + 末尾一次性 drain，避免逐行 `drain(..=pos).collect()` 的最坏 O(n²)。
#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    data_lines: Vec<String>,
    data_bytes: usize,
    overflow: bool,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        let mut cursor = 0usize;
        while let Some(relative) = self.buffer[cursor..].iter().position(|byte| *byte == b'\n') {
            let newline = cursor + relative;
            let mut line_end = newline;
            if line_end > cursor && self.buffer[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            let line = String::from_utf8_lossy(&self.buffer[cursor..line_end]).into_owned();
            cursor = newline + 1;
            self.process_line(&line, &mut events);
        }
        if cursor > 0 {
            self.buffer.drain(..cursor);
        }
        if self.buffer.len() > MAX_SSE_BUFFER_BYTES {
            self.buffer.clear();
            self.data_lines.clear();
            self.data_bytes = 0;
            self.overflow = true;
        }
        events
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.overflow && !self.buffer.is_empty() {
            let line = String::from_utf8_lossy(&self.buffer).trim_end().to_owned();
            self.buffer.clear();
            self.process_line(&line, &mut events);
        } else {
            self.buffer.clear();
        }
        self.dispatch(&mut events);
        self.data_lines.clear();
        self.data_bytes = 0;
        self.overflow = false;
        events
    }

    fn process_line(&mut self, line: &str, events: &mut Vec<SseEvent>) {
        if self.overflow {
            // 超限后丢弃到下一个空行（事件边界）再恢复同步。
            if line.is_empty() {
                self.overflow = false;
            }
            return;
        }
        if line.is_empty() {
            self.dispatch(events);
            return;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            let value = rest.strip_prefix(' ').unwrap_or(rest);
            if self.data_bytes.saturating_add(value.len()) > MAX_SSE_EVENT_BYTES {
                self.data_lines.clear();
                self.data_bytes = 0;
                self.overflow = true;
                return;
            }
            self.data_bytes += value.len();
            self.data_lines.push(value.to_owned());
        }
    }

    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        if self.data_lines.is_empty() {
            return;
        }
        let data = self.data_lines.join("\n");
        self.data_lines.clear();
        self.data_bytes = 0;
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
    /// 是否出现过工具调用（参数/调用输出计入 output/has_output）。
    pub has_tool_use: bool,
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
                    if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                        for call in tool_calls {
                            self.has_tool_use = true;
                            if let Some(function) = call.get("function") {
                                if let Some(name) = function.get("name").and_then(Value::as_str) {
                                    self.output_text.push_str(name);
                                }
                                if let Some(arguments) =
                                    function.get("arguments").and_then(Value::as_str)
                                {
                                    self.output_text.push_str(arguments);
                                }
                            }
                        }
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

    /// 摄入 `mf-proto` IR 流式事件（三协议统一统计）。
    pub fn ingest_ir_event(&mut self, event: &StreamEvent) {
        match event {
            StreamEvent::MessageStart { .. } => {
                self.ok = true;
            }
            StreamEvent::ContentDelta { text } => {
                self.ok = true;
                self.output_text.push_str(text);
            }
            StreamEvent::ThinkingDelta { thinking } => {
                self.ok = true;
                self.output_text.push_str(thinking);
            }
            StreamEvent::ThinkingSignatureDelta { .. } | StreamEvent::RedactedThinking { .. } => {
                self.ok = true;
            }
            StreamEvent::ToolCallDelta {
                name,
                arguments_delta,
                ..
            } => {
                self.ok = true;
                self.has_tool_use = true;
                if let Some(name) = name {
                    self.output_text.push_str(name);
                }
                self.output_text.push_str(arguments_delta);
            }
            StreamEvent::Usage(raw) => {
                self.ok = true;
                if !mf_proto::ir::raw_usage_is_empty(raw) {
                    self.usage_docs.push(raw.clone());
                }
            }
            StreamEvent::MessageStop { finish_reason } => {
                self.ok = true;
                if self.finish_reason.is_none() {
                    self.finish_reason = finish_reason
                        .as_ref()
                        .map(mf_proto::ir::FinishReason::to_openai);
                }
            }
            StreamEvent::Error(_) => {}
        }
    }
}

/// 按上游协议估算 usage（无上游 usage 时形状与协议模板匹配）。
pub fn estimated_usage_for_protocol(
    protocol: &str,
    prompt_tokens: i64,
    output_text: &str,
) -> Value {
    let completion_tokens = super::request::estimate_completion_tokens(output_text);
    match protocol {
        "openai_responses" => json!({
            "input_tokens": prompt_tokens,
            "output_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens,
            "estimated": true
        }),
        "anthropic_messages" => json!({
            "input_tokens": prompt_tokens,
            "output_tokens": completion_tokens,
            "estimated": true
        }),
        "gemini_generate_content" => json!({
            "promptTokenCount": prompt_tokens,
            "candidatesTokenCount": completion_tokens,
            "totalTokenCount": prompt_tokens + completion_tokens,
            "estimated": true
        }),
        _ => estimated_usage(prompt_tokens, output_text),
    }
}

/// 按上游协议解析有效 usage（原始 usage 非空优先；否则按协议形状估算）。
pub fn resolve_usage_for_protocol(
    protocol: &str,
    raw_usage: Value,
    prompt_tokens: i64,
    output_text: &str,
) -> (Value, bool) {
    if let Some(usage) = non_empty_usage(&raw_usage) {
        (usage, false)
    } else {
        (
            estimated_usage_for_protocol(protocol, prompt_tokens, output_text),
            true,
        )
    }
}

/// 提取 OpenAI Chat 协议下的 usage（非流式/流式统一：raw_usage 原始、effective 有效）。
pub fn resolve_usage(raw_usage: Value, prompt_tokens: i64, output_text: &str) -> (Value, bool) {
    resolve_usage_for_protocol("openai_chat", raw_usage, prompt_tokens, output_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_bounds_single_event_and_buffer_then_resyncs() {
        let mut parser = SseParser::new();
        let huge_event = format!("data: {}\n\n", "x".repeat(MAX_SSE_EVENT_BYTES + 10));
        assert!(parser.push_chunk(huge_event.as_bytes()).is_empty());
        // 超限后丢弃到下一个空行（事件边界）再恢复解析。
        let events = parser.push_chunk(b"\ndata: {\"ok\":true}\n\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "{\"ok\":true}");

        let mut parser = SseParser::new();
        let huge = vec![b'a'; MAX_SSE_BUFFER_BYTES + 1024];
        assert!(parser.push_chunk(&huge).is_empty());
        assert_eq!(parser.buffer.len(), 0, "oversized buffer is dropped");
    }

    #[test]
    fn parser_handles_many_events_in_single_chunk_in_order() {
        let mut parser = SseParser::new();
        let payload: String = (0..2000)
            .map(|index| format!("data: {{\"n\":{index}}}\n\n"))
            .collect();
        let events = parser.push_chunk(payload.as_bytes());
        assert_eq!(events.len(), 2000);
        assert_eq!(events[0].data, "{\"n\":0}");
        assert_eq!(events[1999].data, "{\"n\":1999}");
    }
}
