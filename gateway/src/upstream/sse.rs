//! 流式 SSE 增量解析、usage 合并与有效 usage 解析。

use super::request::{content_text, estimated_usage, non_empty_usage};
use mf_billing::{merge_stream_usage, MergeStrategy};
use serde_json::{Map, Value};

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
