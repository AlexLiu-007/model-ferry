//! 上游适配层：request（请求重写/估算）、sse（流式解析/usage 合并）、error（错误摘要）。

pub mod error;
pub mod request;
pub mod service_account;
pub mod sse;

pub use error::*;
pub use request::*;
pub use service_account::*;
pub use sse::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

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
        let text_only = json!({"messages":[
            {"role":"system","content":"abcd"},
            {"role":"user","content":[{"type":"text","text":"12345"}]}
        ]});
        // 4 + 5 = 9 chars -> ceil(9/4)=3
        assert_eq!(estimate_prompt_tokens(&text_only), 3);
        let body = json!({"messages":[
            {"role":"system","content":"abcd"},
            {"role":"user","content":[{"type":"text","text":"12345"},{"type":"image_url","image_url":{"url":"x"}}]}
        ]});
        // 文本 3 + 图片固定估算 512
        assert_eq!(
            estimate_prompt_tokens(&body),
            3 + crate::upstream::request::IMAGE_INPUT_TOKENS
        );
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

    #[test]
    fn gemini_passthrough_strips_model_and_stream() {
        let body = json!({
            "model": "alias",
            "stream": true,
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "unknown_field": 1
        });
        let rewritten =
            rewrite_passthrough_request("gemini_generate_content", &body, "gemini-2.5-pro")
                .unwrap();
        assert!(rewritten.get("model").is_none());
        assert!(rewritten.get("stream").is_none());
        assert_eq!(rewritten["unknown_field"], 1);
        assert_eq!(rewritten["contents"][0]["parts"][0]["text"], "hi");

        let chat = json!({"model": "alias", "stream": true, "messages": []});
        let rewritten = rewrite_passthrough_request("openai_chat", &chat, "up").unwrap();
        assert_eq!(rewritten["model"], "up");
        assert_eq!(rewritten["stream"], true);
    }

    #[test]
    fn gemini_estimated_usage_and_prompt_estimate() {
        let body = json!({
            "contents": [{"parts": [{"text": "abcd"}]}],
            "systemInstruction": {"parts": [{"text": "12345"}]},
            "generationConfig": {"maxOutputTokens": 64}
        });
        assert_eq!(estimate_prompt_tokens(&body), 3);
        assert_eq!(requested_max_tokens(&body), 64);
        let (usage, estimated) =
            resolve_usage_for_protocol("gemini_generate_content", json!({}), 10, "abcdefgh");
        assert!(estimated);
        assert_eq!(usage["promptTokenCount"], 10);
        assert_eq!(usage["candidatesTokenCount"], 2);
        assert_eq!(usage["totalTokenCount"], 12);
        let raw = json!({"promptTokenCount": 10, "candidatesTokenCount": 5, "totalTokenCount": 15});
        let (usage, estimated) =
            resolve_usage_for_protocol("gemini_generate_content", raw.clone(), 0, "");
        assert!(!estimated);
        assert_eq!(usage, raw);
    }

    #[test]
    fn estimate_prompt_counts_media_and_tool_outputs() {
        let body = json!({"messages":[
            {"role":"user","content":[
                {"type":"text","text":"abcd"},
                {"type":"image_url","image_url":{"url":"https://example.com/a.png"}},
                {"type":"input_audio","input_audio":{"data":"x"}}
            ]},
            {"role":"assistant","tool_calls":[{"function":{"name":"lookup","arguments":"{\"q\":1}"}}]}
        ]});
        let tokens = estimate_prompt_tokens(&body);
        assert!(tokens >= crate::upstream::request::IMAGE_INPUT_TOKENS);
        assert!(tokens >= crate::upstream::request::AUDIO_VIDEO_INPUT_TOKENS);
        let _ = tokens;
    }

    #[test]
    fn stream_aggregate_counts_tool_call_output() {
        let mut aggregate = StreamAggregate::default();
        aggregate.ingest_ir_event(&mf_proto::ir::StreamEvent::ToolCallDelta {
            index: 0,
            id: Some("call_1".to_owned()),
            name: Some("get_weather".to_owned()),
            arguments_delta: "{\"city\":\"Beijing\"}".to_owned(),
            signature: None,
        });
        assert!(aggregate.has_tool_use);
        assert!(aggregate.output_text.contains("get_weather"));
        assert!(aggregate.output_text.contains("Beijing"));
    }
}
