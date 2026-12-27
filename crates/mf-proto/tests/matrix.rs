//! REQ-041 mf-proto 金标准测试：3×3 入口/上游矩阵（非流式 + 流式）、映射、usage 原始捕获、
//! 错误格式与能力不支持明确报错。

use mf_proto::capabilities::check_request;
use mf_proto::entry;
use mf_proto::error::{ProtoError, ProtocolError};
use mf_proto::ir::{
    ChatRequest, ChatResponse, ContentBlock, FinishReason, Message, Role, StreamEvent,
    ThinkingConfig, Tool, ToolChoice, ANTHROPIC_MESSAGES, OPENAI_CHAT, OPENAI_RESPONSES,
};
use mf_proto::upstream;
use serde_json::{json, Value};

const PROTOCOLS: [&str; 3] = [OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES];

fn sample_request_ir(include_stop: bool) -> ChatRequest {
    ChatRequest {
        model: "alias-model".to_owned(),
        system: Some("You are helpful.".to_owned()),
        messages: vec![
            Message::text(Role::User, "hello"),
            Message::new(
                Role::Assistant,
                vec![ContentBlock::tool_use(
                    "call_1",
                    "get_weather",
                    json!({"city": "Paris"}),
                )],
            ),
            Message::new(
                Role::Tool,
                vec![ContentBlock::tool_result("call_1", "sunny", false)],
            ),
        ],
        tools: vec![Tool {
            name: "get_weather".to_owned(),
            description: Some("Get weather".to_owned()),
            parameters: json!({"type": "object", "properties": {"city": {"type": "string"}}}),
        }],
        tool_choice: Some(ToolChoice::Auto),
        temperature: Some(0.5),
        top_p: Some(0.9),
        max_tokens: Some(2048),
        stop: if include_stop {
            vec!["END".to_owned()]
        } else {
            Vec::new()
        },
        stream: true,
        thinking: Some(ThinkingConfig::from_effort("low")),
        ..ChatRequest::default()
    }
}

fn entry_request_fixture(protocol: &str) -> Value {
    match protocol {
        OPENAI_CHAT => json!({
            "model": "alias-model",
            "messages": [
                {"role": "system", "content": "You are helpful."},
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": null, "tool_calls": [{
                    "id": "call_1", "type": "function",
                    "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}
                }]},
                {"role": "tool", "tool_call_id": "call_1", "content": "sunny"}
            ],
            "tools": [{"type": "function", "function": {
                "name": "get_weather", "description": "Get weather",
                "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
            }}],
            "tool_choice": "auto",
            "temperature": 0.5,
            "top_p": 0.9,
            "max_tokens": 2048,
            "stop": ["END"],
            "stream": true,
            "reasoning_effort": "low"
        }),
        OPENAI_RESPONSES => json!({
            "model": "alias-model",
            "instructions": "You are helpful.",
            "input": [
                {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "hello"}]},
                {"type": "function_call", "call_id": "call_1", "name": "get_weather", "arguments": "{\"city\":\"Paris\"}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "sunny"}
            ],
            "tools": [{"type": "function", "name": "get_weather", "description": "Get weather",
                "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}}],
            "tool_choice": "auto",
            "temperature": 0.5,
            "top_p": 0.9,
            "max_output_tokens": 2048,
            "stream": true,
            "reasoning": {"effort": "low"}
        }),
        ANTHROPIC_MESSAGES => json!({
            "model": "alias-model",
            "system": "You are helpful.",
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": "hello"}]},
                {"role": "assistant", "content": [{"type": "tool_use", "id": "call_1", "name": "get_weather", "input": {"city": "Paris"}}]},
                {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "call_1", "content": "sunny"}]}
            ],
            "tools": [{"name": "get_weather", "description": "Get weather",
                "input_schema": {"type": "object", "properties": {"city": {"type": "string"}}}}],
            "tool_choice": {"type": "auto"},
            "temperature": 0.5,
            "top_p": 0.9,
            "max_tokens": 2048,
            "stop_sequences": ["END"],
            "stream": true,
            "thinking": {"type": "enabled", "budget_tokens": 1024}
        }),
        other => panic!("unknown protocol {other}"),
    }
}

fn upstream_response_fixture(protocol: &str) -> (Value, i64, i64) {
    match protocol {
        OPENAI_CHAT => (
            json!({
                "id": "chatcmpl-1",
                "object": "chat.completion",
                "model": "up-model",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": "hi there",
                        "reasoning_content": "think",
                        "tool_calls": [{
                            "id": "call_9", "type": "function",
                            "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}
                        }]
                    },
                    "finish_reason": "tool_calls"
                }],
                "usage": {
                    "prompt_tokens": 100, "completion_tokens": 50, "total_tokens": 150,
                    "custom": {"keep": "chat"}
                }
            }),
            100,
            50,
        ),
        OPENAI_RESPONSES => (
            json!({
                "id": "resp_1",
                "object": "response",
                "status": "completed",
                "model": "up-model",
                "output": [
                    {"type": "reasoning", "id": "rs_1", "summary": [{"type": "summary_text", "text": "think"}]},
                    {"type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
                        "content": [{"type": "output_text", "text": "hi there"}]},
                    {"type": "function_call", "id": "fc_1", "call_id": "call_9", "name": "get_weather",
                        "arguments": "{\"city\":\"Paris\"}"}
                ],
                "usage": {
                    "input_tokens": 200, "output_tokens": 80, "total_tokens": 280,
                    "input_tokens_details": {"cached_tokens": 5},
                    "output_tokens_details": {"reasoning_tokens": 10},
                    "custom": {"keep": "responses"}
                }
            }),
            200,
            80,
        ),
        ANTHROPIC_MESSAGES => (
            json!({
                "id": "msg_1",
                "type": "message",
                "role": "assistant",
                "model": "up-model",
                "content": [
                    {"type": "thinking", "thinking": "think", "signature": "sig"},
                    {"type": "text", "text": "hi there"},
                    {"type": "tool_use", "id": "call_9", "name": "get_weather", "input": {"city": "Paris"}}
                ],
                "stop_reason": "tool_use",
                "stop_sequence": null,
                "usage": {
                    "input_tokens": 300, "output_tokens": 60,
                    "cache_read_input_tokens": 7,
                    "custom": {"keep": "anthropic"}
                }
            }),
            300,
            60,
        ),
        other => panic!("unknown protocol {other}"),
    }
}

fn upstream_stream_fixture(protocol: &str) -> (Vec<Value>, i64, i64) {
    match protocol {
        OPENAI_CHAT => (
            vec![
                json!({"id": "chatcmpl-s", "model": "up-model", "choices": [{"index": 0, "delta": {"role": "assistant", "content": "hi"}, "finish_reason": null}]}),
                json!({"id": "chatcmpl-s", "model": "up-model", "choices": [{"index": 0, "delta": {"content": " there"}, "finish_reason": null}]}),
                json!({"id": "chatcmpl-s", "model": "up-model", "choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "id": "call_9", "type": "function", "function": {"name": "get_weather", "arguments": "{\"city\":"}}]}, "finish_reason": null}]}),
                json!({"id": "chatcmpl-s", "model": "up-model", "choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "function": {"arguments": "\"Paris\"}"}}]}, "finish_reason": "tool_calls"}]}),
                json!({"id": "chatcmpl-s", "model": "up-model", "choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 50, "total_tokens": 150, "custom": {"stream": "chat"}}}),
            ],
            100,
            50,
        ),
        OPENAI_RESPONSES => (
            vec![
                json!({"type": "response.created", "sequence_number": 0, "response": {"id": "resp_s", "object": "response", "status": "in_progress", "model": "up-model", "output": []}}),
                json!({"type": "response.output_text.delta", "sequence_number": 1, "item_id": "msg_1", "output_index": 0, "content_index": 0, "delta": "hi"}),
                json!({"type": "response.output_text.delta", "sequence_number": 2, "item_id": "msg_1", "output_index": 0, "content_index": 0, "delta": " there"}),
                json!({"type": "response.output_item.added", "sequence_number": 3, "output_index": 1, "item": {"id": "fc_9", "type": "function_call", "call_id": "call_9", "name": "get_weather", "arguments": ""}}),
                json!({"type": "response.function_call_arguments.delta", "sequence_number": 4, "item_id": "fc_9", "output_index": 1, "delta": "{\"city\":\"Paris\"}"}),
                json!({"type": "response.completed", "sequence_number": 5, "response": {"id": "resp_s", "object": "response", "status": "completed", "model": "up-model", "output": [{"type": "function_call", "id": "fc_9", "call_id": "call_9", "name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}], "usage": {"input_tokens": 200, "output_tokens": 80, "total_tokens": 280, "custom": {"stream": "responses"}}}}),
            ],
            200,
            80,
        ),
        ANTHROPIC_MESSAGES => (
            vec![
                json!({"type": "message_start", "message": {"id": "msg_s", "type": "message", "role": "assistant", "model": "up-model", "content": [], "usage": {"input_tokens": 300, "output_tokens": 1, "cache_read_input_tokens": 7}}}),
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "hi"}}),
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": " there"}}),
                json!({"type": "content_block_start", "index": 1, "content_block": {"type": "tool_use", "id": "call_9", "name": "get_weather", "input": {}}}),
                json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"city\":\"Paris\"}"}}),
                json!({"type": "content_block_stop", "index": 1}),
                json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 60}}),
                json!({"type": "message_stop"}),
            ],
            300,
            60,
        ),
        other => panic!("unknown protocol {other}"),
    }
}

fn parse_frames(rendered: &str) -> Vec<(Option<String>, Value)> {
    let mut frames = Vec::new();
    let mut event_name: Option<String> = None;
    for line in rendered.lines() {
        if let Some(rest) = line.strip_prefix("event:") {
            event_name = Some(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix("data:") {
            let data = rest.trim();
            if data == "[DONE]" {
                frames.push((None, json!("[DONE]")));
            } else if let Ok(value) = serde_json::from_str::<Value>(data) {
                frames.push((event_name.clone(), value));
            }
            event_name = None;
        }
    }
    frames
}

#[test]
fn entry_parsers_produce_equivalent_ir() {
    for protocol in PROTOCOLS {
        let body = entry_request_fixture(protocol);
        let ir = entry::parse_request(protocol, &body)
            .unwrap_or_else(|err| panic!("{protocol} parse failed: {err}"));
        assert_eq!(ir.model, "alias-model", "{protocol}");
        assert_eq!(ir.system.as_deref(), Some("You are helpful."), "{protocol}");
        assert_eq!(ir.max_tokens, Some(2048), "{protocol}");
        assert_eq!(ir.temperature, Some(0.5), "{protocol}");
        assert_eq!(ir.top_p, Some(0.9), "{protocol}");
        assert!(ir.stream, "{protocol}");
        assert_eq!(ir.tools.len(), 1, "{protocol}");
        assert_eq!(ir.tools[0].name, "get_weather", "{protocol}");
        assert_eq!(ir.tool_choice, Some(ToolChoice::Auto), "{protocol}");
        assert_eq!(ir.messages.len(), 3, "{protocol}");
        assert!(
            matches!(
                &ir.messages[1].content[0],
                ContentBlock::ToolUse { id, name, input }
                    if id == "call_1" && name == "get_weather" && input["city"] == "Paris"
            ),
            "{protocol}: tool_use mapping"
        );
        assert!(
            matches!(
                &ir.messages[2].content[0],
                ContentBlock::ToolResult { tool_use_id, content, .. }
                    if tool_use_id == "call_1" && content == "sunny"
            ),
            "{protocol}: tool_result mapping"
        );
        let thinking = ir.thinking.as_ref().expect("thinking");
        assert!(thinking.enabled, "{protocol}");
        assert_eq!(thinking.effective_budget(), Some(1024), "{protocol}");
        let expected_stop = if protocol == OPENAI_RESPONSES {
            Vec::<String>::new()
        } else {
            vec!["END".to_owned()]
        };
        assert_eq!(ir.stop, expected_stop, "{protocol}");
    }
}

#[test]
fn upstream_builders_map_system_tools_limits_stop_and_thinking() {
    let ir = sample_request_ir(true);
    check_request(&ir, OPENAI_CHAT, OPENAI_CHAT).unwrap();

    let chat = upstream::build_request(OPENAI_CHAT, &ir, "up-model", true).unwrap();
    assert_eq!(chat["model"], "up-model");
    assert_eq!(chat["messages"][0]["role"], "system");
    assert_eq!(chat["messages"][0]["content"], "You are helpful.");
    assert_eq!(chat["messages"][1]["role"], "user");
    assert_eq!(chat["messages"][2]["role"], "assistant");
    assert_eq!(
        chat["messages"][2]["tool_calls"][0]["function"]["name"],
        "get_weather"
    );
    assert_eq!(chat["messages"][3]["role"], "tool");
    assert_eq!(chat["messages"][3]["tool_call_id"], "call_1");
    assert_eq!(chat["max_tokens"], 2048);
    assert_eq!(chat["stop"], "END");
    assert_eq!(chat["tools"][0]["type"], "function");
    assert_eq!(chat["tools"][0]["function"]["name"], "get_weather");
    assert_eq!(chat["tool_choice"], "auto");
    assert_eq!(chat["reasoning_effort"], "low");
    assert_eq!(chat["stream"], true);

    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up-model", true).unwrap();
    assert_eq!(anthropic["model"], "up-model");
    assert_eq!(anthropic["system"], "You are helpful.");
    assert_eq!(anthropic["max_tokens"], 2048);
    assert_eq!(anthropic["stop_sequences"], json!(["END"]));
    assert_eq!(anthropic["tools"][0]["name"], "get_weather");
    assert!(anthropic["tools"][0]["input_schema"]["properties"]["city"].is_object());
    assert_eq!(anthropic["tool_choice"], json!({"type": "auto"}));
    assert_eq!(
        anthropic["thinking"],
        json!({"type": "enabled", "budget_tokens": 1024})
    );
    assert_eq!(anthropic["stream"], true);
    let roles: Vec<&str> = anthropic["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, vec!["user", "assistant", "user"]);
    assert_eq!(anthropic["messages"][1]["content"][0]["type"], "tool_use");
    assert_eq!(
        anthropic["messages"][2]["content"][0]["type"],
        "tool_result"
    );

    // stop 无法映射到 OpenAI Responses：显式报错而非静默丢弃。
    let err = check_request(&ir, OPENAI_CHAT, OPENAI_RESPONSES).unwrap_err();
    assert_eq!(
        err,
        ProtoError::UnsupportedCapability {
            field: "stop".to_owned(),
            protocol: OPENAI_RESPONSES.to_owned()
        }
    );
    let build_err = upstream::build_request(OPENAI_RESPONSES, &ir, "up-model", true).unwrap_err();
    assert!(matches!(
        build_err,
        ProtoError::UnsupportedCapability { ref field, .. } if field == "stop"
    ));
    let protocol_error = err.to_protocol_error();
    assert_eq!(protocol_error.http_status, 400);
    assert_eq!(protocol_error.code, "unsupported_capability");
    assert_eq!(protocol_error.param.as_deref(), Some("stop"));

    let ir_without_stop = sample_request_ir(false);
    let responses =
        upstream::build_request(OPENAI_RESPONSES, &ir_without_stop, "up-model", true).unwrap();
    assert_eq!(responses["model"], "up-model");
    assert_eq!(responses["instructions"], "You are helpful.");
    assert_eq!(responses["max_output_tokens"], 2048);
    assert_eq!(responses["tools"][0]["type"], "function");
    assert_eq!(responses["tools"][0]["name"], "get_weather");
    assert_eq!(responses["tool_choice"], "auto");
    assert_eq!(responses["reasoning"], json!({"effort": "low"}));
    assert_eq!(responses["stream"], true);
    let input_types: Vec<&str> = responses["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        input_types,
        vec!["message", "function_call", "function_call_output"]
    );
}

#[test]
fn three_by_three_non_stream_matrix_captures_raw_usage() {
    for upstream_protocol in PROTOCOLS {
        let (fixture, expected_prompt, expected_completion) =
            upstream_response_fixture(upstream_protocol);
        let parsed = upstream::parse_response(upstream_protocol, &fixture)
            .unwrap_or_else(|err| panic!("{upstream_protocol} parse failed: {err}"));
        assert_eq!(parsed.finish_reason, FinishReason::ToolCalls);
        assert_eq!(parsed.content.len(), 3, "{upstream_protocol}");
        assert!(matches!(
            &parsed.content[0],
            ContentBlock::Thinking { thinking, .. } if thinking == "think"
        ));
        assert!(matches!(
            &parsed.content[1],
            ContentBlock::Text { text } if text == "hi there"
        ));
        assert!(matches!(
            &parsed.content[2],
            ContentBlock::ToolUse { id, name, input }
                if id == "call_9" && name == "get_weather" && input["city"] == "Paris"
        ));
        // 原始 usage 完整保留（不裁剪自定义字段）。
        assert_eq!(
            parsed.usage_raw["custom"]["keep"],
            json!(match upstream_protocol {
                OPENAI_CHAT => "chat",
                OPENAI_RESPONSES => "responses",
                _ => "anthropic",
            }),
            "{upstream_protocol}: raw usage preserved"
        );
        match upstream_protocol {
            OPENAI_CHAT => {
                assert_eq!(parsed.usage_raw["prompt_tokens"], 100);
                assert_eq!(parsed.usage_raw["completion_tokens"], 50);
            }
            OPENAI_RESPONSES => {
                assert_eq!(parsed.usage_raw["input_tokens"], 200);
                assert_eq!(parsed.usage_raw["output_tokens"], 80);
                assert_eq!(parsed.usage_raw["input_tokens_details"]["cached_tokens"], 5);
            }
            _ => {
                assert_eq!(parsed.usage_raw["input_tokens"], 300);
                assert_eq!(parsed.usage_raw["output_tokens"], 60);
                assert_eq!(parsed.usage_raw["cache_read_input_tokens"], 7);
            }
        }

        for entry_protocol in PROTOCOLS {
            let rendered =
                entry::render_response(entry_protocol, &parsed).expect("render response");
            match entry_protocol {
                OPENAI_CHAT => {
                    assert_eq!(rendered["object"], "chat.completion");
                    let message = &rendered["choices"][0]["message"];
                    assert_eq!(message["content"], "hi there");
                    assert_eq!(message["reasoning_content"], "think");
                    assert_eq!(message["tool_calls"][0]["function"]["name"], "get_weather");
                    assert_eq!(
                        message["tool_calls"][0]["function"]["arguments"],
                        "{\"city\":\"Paris\"}"
                    );
                    assert_eq!(rendered["choices"][0]["finish_reason"], "tool_calls");
                    assert_eq!(rendered["usage"]["prompt_tokens"], expected_prompt);
                    assert_eq!(rendered["usage"]["completion_tokens"], expected_completion);
                    assert_eq!(
                        rendered["usage"]["total_tokens"],
                        expected_prompt + expected_completion
                    );
                }
                OPENAI_RESPONSES => {
                    assert_eq!(rendered["object"], "response");
                    assert_eq!(rendered["status"], "completed");
                    assert_eq!(rendered["output_text"], "hi there");
                    let output = rendered["output"].as_array().unwrap();
                    assert!(output.iter().any(|item| item["type"] == "message"
                        && item["content"][0]["text"] == "hi there"));
                    let function_call = output
                        .iter()
                        .find(|item| item["type"] == "function_call")
                        .expect("function_call output");
                    assert_eq!(function_call["call_id"], "call_9");
                    assert_eq!(function_call["name"], "get_weather");
                    assert_eq!(function_call["arguments"], "{\"city\":\"Paris\"}");
                    assert_eq!(rendered["usage"]["input_tokens"], expected_prompt);
                    assert_eq!(rendered["usage"]["output_tokens"], expected_completion);
                }
                _ => {
                    assert_eq!(rendered["type"], "message");
                    assert_eq!(rendered["role"], "assistant");
                    assert_eq!(rendered["stop_reason"], "tool_use");
                    let content = rendered["content"].as_array().unwrap();
                    let expected_signature = if upstream_protocol == ANTHROPIC_MESSAGES {
                        "sig"
                    } else {
                        ""
                    };
                    assert!(content.iter().any(|block| block["type"] == "thinking"
                        && block["thinking"] == "think"
                        && block["signature"] == expected_signature));
                    assert!(content
                        .iter()
                        .any(|block| block["type"] == "text" && block["text"] == "hi there"));
                    assert!(
                        content
                            .iter()
                            .any(|block| block["type"] == "tool_use"
                                && block["name"] == "get_weather")
                    );
                    assert_eq!(rendered["usage"]["input_tokens"], expected_prompt);
                    assert_eq!(rendered["usage"]["output_tokens"], expected_completion);
                }
            }
        }
    }
}

fn decode_stream(protocol: &str, events: &[Value]) -> Vec<StreamEvent> {
    let mut decoder = upstream::build_decoder(protocol).expect("decoder");
    let mut ir_events = Vec::new();
    for event in events {
        ir_events.extend(decoder.decode(&event.to_string()));
    }
    ir_events.extend(decoder.finish());
    ir_events
}

#[test]
fn three_by_three_streaming_matrix_renders_entry_protocol_and_preserves_raw_usage() {
    for upstream_protocol in PROTOCOLS {
        let (fixture, expected_prompt, expected_completion) =
            upstream_stream_fixture(upstream_protocol);
        let ir_events = decode_stream(upstream_protocol, &fixture);

        let mut text = String::new();
        let mut tool_id = String::new();
        let mut tool_name = String::new();
        let mut tool_args = String::new();
        let mut usage_docs: Vec<Value> = Vec::new();
        let mut finish_reason = None;
        assert!(
            matches!(ir_events.first(), Some(StreamEvent::MessageStart { .. })),
            "{upstream_protocol}: first event must be MessageStart"
        );
        for event in &ir_events {
            match event {
                StreamEvent::ContentDelta { text: delta } => text.push_str(delta),
                StreamEvent::ToolCallDelta {
                    id,
                    name,
                    arguments_delta,
                    ..
                } => {
                    if let Some(id) = id {
                        tool_id = id.clone();
                    }
                    if let Some(name) = name {
                        tool_name = name.clone();
                    }
                    tool_args.push_str(arguments_delta);
                }
                StreamEvent::Usage(raw) => {
                    assert!(!raw.as_object().unwrap().is_empty());
                    usage_docs.push(raw.clone());
                }
                StreamEvent::MessageStop {
                    finish_reason: reason,
                } => {
                    finish_reason = reason.clone();
                }
                StreamEvent::Error(error) => panic!("{upstream_protocol} error: {error:?}"),
                _ => {}
            }
        }
        assert_eq!(text, "hi there", "{upstream_protocol}");
        assert_eq!(tool_id, "call_9", "{upstream_protocol}");
        assert_eq!(tool_name, "get_weather", "{upstream_protocol}");
        assert_eq!(tool_args, "{\"city\":\"Paris\"}", "{upstream_protocol}");
        assert_eq!(
            finish_reason,
            Some(FinishReason::ToolCalls),
            "{upstream_protocol}"
        );
        assert!(!usage_docs.is_empty(), "{upstream_protocol}: usage events");

        // 流式 usage 原始捕获：按事件合并后保留自定义字段与协议原始字段。
        let mut merged = serde_json::Map::new();
        for doc in &usage_docs {
            for (key, value) in doc.as_object().unwrap() {
                if !value.is_null() {
                    merged.insert(key.clone(), value.clone());
                }
            }
        }
        let merged = Value::Object(merged);
        let raw_marker = match upstream_protocol {
            OPENAI_CHAT => merged["custom"]["stream"].clone(),
            OPENAI_RESPONSES => merged["custom"]["stream"].clone(),
            _ => merged["cache_read_input_tokens"].clone(),
        };
        let expected_marker = match upstream_protocol {
            OPENAI_CHAT => json!("chat"),
            OPENAI_RESPONSES => json!("responses"),
            _ => json!(7),
        };
        assert_eq!(
            raw_marker, expected_marker,
            "{upstream_protocol}: raw stream usage preserved"
        );

        for entry_protocol in PROTOCOLS {
            let mut encoder = entry::build_encoder(entry_protocol, "alias-model").expect("encoder");
            let mut rendered = String::new();
            for event in &ir_events {
                rendered.push_str(&encoder.encode(event));
            }
            rendered.push_str(&encoder.finish());
            let frames = parse_frames(&rendered);
            assert!(
                !frames.is_empty(),
                "{entry_protocol} <- {upstream_protocol}"
            );
            match entry_protocol {
                OPENAI_CHAT => {
                    assert!(frames.iter().any(|(_, data)| data == "[DONE]"));
                    let mut delta_text = String::new();
                    let mut arguments = String::new();
                    let mut finish = Value::Null;
                    let mut usage = Value::Null;
                    for (_, data) in &frames {
                        if data == "[DONE]" {
                            continue;
                        }
                        if let Some(choices) = data.get("choices").and_then(Value::as_array) {
                            for choice in choices {
                                if let Some(content) = choice
                                    .get("delta")
                                    .and_then(|delta| delta.get("content"))
                                    .and_then(Value::as_str)
                                {
                                    delta_text.push_str(content);
                                }
                                if let Some(calls) = choice
                                    .get("delta")
                                    .and_then(|delta| delta.get("tool_calls"))
                                    .and_then(Value::as_array)
                                {
                                    for call in calls {
                                        if let Some(arguments_delta) = call
                                            .get("function")
                                            .and_then(|function| function.get("arguments"))
                                            .and_then(Value::as_str)
                                        {
                                            arguments.push_str(arguments_delta);
                                        }
                                    }
                                }
                                if let Some(reason) =
                                    choice.get("finish_reason").and_then(Value::as_str)
                                {
                                    finish = json!(reason);
                                }
                            }
                        }
                        if let Some(value) = data.get("usage") {
                            usage = value.clone();
                        }
                    }
                    assert_eq!(delta_text, "hi there");
                    assert_eq!(arguments, "{\"city\":\"Paris\"}");
                    assert_eq!(finish, "tool_calls");
                    assert_eq!(usage["prompt_tokens"], expected_prompt);
                    assert_eq!(usage["completion_tokens"], expected_completion);
                }
                OPENAI_RESPONSES => {
                    let mut delta_text = String::new();
                    let mut arguments = String::new();
                    let mut completed = Value::Null;
                    for (event, data) in &frames {
                        match event.as_deref().unwrap_or("") {
                            "response.output_text.delta" => {
                                delta_text.push_str(data["delta"].as_str().unwrap_or(""));
                            }
                            "response.function_call_arguments.delta" => {
                                arguments.push_str(data["delta"].as_str().unwrap_or(""));
                            }
                            "response.completed" => {
                                completed = data["response"].clone();
                            }
                            _ => {}
                        }
                    }
                    assert_eq!(delta_text, "hi there");
                    assert_eq!(arguments, "{\"city\":\"Paris\"}");
                    assert_eq!(completed["status"], "completed");
                    assert_eq!(completed["usage"]["input_tokens"], expected_prompt);
                    assert_eq!(completed["usage"]["output_tokens"], expected_completion);
                    assert!(completed["output"].as_array().unwrap().iter().any(|item| {
                        item["type"] == "function_call" && item["call_id"] == "call_9"
                    }));
                }
                _ => {
                    let mut delta_text = String::new();
                    let mut arguments = String::new();
                    let mut message_delta = Value::Null;
                    let mut has_message_start = false;
                    let mut has_message_stop = false;
                    for (event, data) in &frames {
                        match event.as_deref().unwrap_or("") {
                            "message_start" => has_message_start = true,
                            "content_block_delta" => {
                                if data["delta"]["type"] == "text_delta" {
                                    delta_text
                                        .push_str(data["delta"]["text"].as_str().unwrap_or(""));
                                } else if data["delta"]["type"] == "input_json_delta" {
                                    arguments.push_str(
                                        data["delta"]["partial_json"].as_str().unwrap_or(""),
                                    );
                                }
                            }
                            "message_delta" => message_delta = data.clone(),
                            "message_stop" => has_message_stop = true,
                            _ => {}
                        }
                    }
                    assert!(has_message_start);
                    assert!(has_message_stop);
                    assert_eq!(delta_text, "hi there");
                    assert_eq!(arguments, "{\"city\":\"Paris\"}");
                    assert_eq!(message_delta["delta"]["stop_reason"], "tool_use");
                    assert_eq!(message_delta["usage"]["input_tokens"], expected_prompt);
                    assert_eq!(message_delta["usage"]["output_tokens"], expected_completion);
                }
            }
        }
    }
}

#[test]
fn error_bodies_follow_entry_protocol_format() {
    let error = ProtocolError::new(
        400,
        "invalid_request_error",
        "invalid_request_error",
        "bad request",
    )
    .with_param("model");
    let (status, chat) = entry::render_error(OPENAI_CHAT, &error);
    assert_eq!(status, 400);
    assert_eq!(chat["error"]["message"], "bad request");
    assert_eq!(chat["error"]["type"], "invalid_request_error");
    assert_eq!(chat["error"]["code"], "invalid_request_error");
    assert_eq!(chat["error"]["param"], "model");

    let (status, responses) = entry::render_error(OPENAI_RESPONSES, &error);
    assert_eq!(status, 400);
    assert_eq!(responses["error"]["message"], "bad request");
    assert_eq!(responses["error"]["code"], "invalid_request_error");

    let (status, anthropic) = entry::render_error(ANTHROPIC_MESSAGES, &error);
    assert_eq!(status, 400);
    assert_eq!(anthropic["type"], "error");
    assert_eq!(anthropic["error"]["type"], "invalid_request_error");
    assert_eq!(anthropic["error"]["message"], "bad request");
    assert!(anthropic["error"].get("code").is_none());
    assert!(anthropic.get("error").unwrap().get("param").is_none());

    let auth = ProtocolError::new(
        401,
        "invalid_api_key",
        "invalid_request_error",
        "Incorrect API key provided.",
    );
    let (status, body) = entry::render_error(ANTHROPIC_MESSAGES, &auth);
    assert_eq!(status, 401);
    assert_eq!(body["error"]["type"], "authentication_error");

    let rate = ProtocolError::new(429, "rate_limit_exceeded", "rate_limit_error", "slow down");
    let (status, body) = entry::render_error(ANTHROPIC_MESSAGES, &rate);
    assert_eq!(status, 429);
    assert_eq!(body["error"]["type"], "rate_limit_error");

    let server = ProtocolError::new(502, "upstream_error", "upstream_error", "upstream down");
    let (status, body) = entry::render_error(ANTHROPIC_MESSAGES, &server);
    assert_eq!(status, 502);
    assert_eq!(body["error"]["type"], "api_error");
}

#[test]
fn request_errors_are_explicit() {
    let missing = entry::parse_request(OPENAI_CHAT, &json!({"model": "m"})).unwrap_err();
    assert_eq!(missing, ProtoError::MissingField("messages".to_owned()));

    let unsupported = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": [{"type": "input_audio", "input_audio": {}}]}]
        }),
    )
    .unwrap_err();
    assert!(matches!(
        unsupported,
        ProtoError::UnsupportedCapability { ref field, .. } if field.contains("input_audio")
    ));

    let responses_stop = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({"model": "m", "input": "hi", "stop": ["END"]}),
    )
    .unwrap_err();
    assert_eq!(
        responses_stop,
        ProtoError::UnsupportedCapability {
            field: "stop".to_owned(),
            protocol: OPENAI_RESPONSES.to_owned()
        }
    );

    let anthropic_role = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({"model": "m", "messages": [{"role": "system", "content": "x"}]}),
    )
    .unwrap_err();
    assert!(matches!(
        anthropic_role,
        ProtoError::UnsupportedCapability { ref field, .. } if field.contains("role=system")
    ));
}

#[test]
fn upstream_error_mapping_extracts_protocol_fields() {
    let chat = upstream::map_error(
        OPENAI_CHAT,
        400,
        r#"{"error":{"code":"bad_request","type":"invalid_request_error","message":"bad param","param":"model"}}"#,
    );
    assert_eq!(chat.code, "bad_request");
    assert_eq!(chat.message, "bad param");
    assert_eq!(chat.param.as_deref(), Some("model"));

    let responses = upstream::map_error(
        OPENAI_RESPONSES,
        429,
        r#"{"error":{"code":"rate_limit_exceeded","message":"slow down"}}"#,
    );
    assert_eq!(responses.http_status, 429);
    assert_eq!(responses.code, "rate_limit_exceeded");
    assert_eq!(responses.message, "slow down");

    let anthropic = upstream::map_error(
        ANTHROPIC_MESSAGES,
        529,
        r#"{"type":"error","error":{"type":"overloaded_error","message":"busy"}}"#,
    );
    assert_eq!(anthropic.http_status, 529);
    assert_eq!(anthropic.error_type, "overloaded_error");
    assert_eq!(anthropic.message, "busy");
}

#[test]
fn endpoint_suffixes_and_protocol_labels() {
    assert_eq!(
        upstream::endpoint_suffix(OPENAI_CHAT),
        Some("chat/completions")
    );
    assert_eq!(
        upstream::endpoint_suffix(OPENAI_RESPONSES),
        Some("responses")
    );
    assert_eq!(
        upstream::endpoint_suffix(ANTHROPIC_MESSAGES),
        Some("v1/messages")
    );
    assert_eq!(upstream::endpoint_suffix("gemini_generate_content"), None);
    assert_eq!(
        mf_proto::protocol_label(OPENAI_RESPONSES),
        "OpenAI Responses"
    );
}

#[test]
fn thinking_round_trips_between_protocols() {
    // Anthropic budget 2048（≤4096）→ high 档（ADR-008 §2.2.2：medium 档等价 high）。
    let request = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 4096,
            "messages": [{"role": "user", "content": "hi"}],
            "thinking": {"type": "enabled", "budget_tokens": 2048}
        }),
    )
    .unwrap();
    let chat = upstream::build_request(OPENAI_CHAT, &request, "up", false).unwrap();
    assert_eq!(chat["reasoning_effort"], "high");
    let responses = upstream::build_request(OPENAI_RESPONSES, &request, "up", false).unwrap();
    assert_eq!(responses["reasoning"]["effort"], "high");
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &request, "up", false).unwrap();
    assert_eq!(
        anthropic["thinking"],
        json!({"type": "enabled", "budget_tokens": 2048})
    );

    // 预算档位：≤1024→low、≤4096→high、>4096→max。
    for (budget, expected_effort) in [(512, "low"), (1024, "low"), (4096, "high"), (8192, "max")] {
        let request = entry::parse_request(
            ANTHROPIC_MESSAGES,
            &json!({
                "model": "m",
                "max_tokens": 20000,
                "messages": [{"role": "user", "content": "hi"}],
                "thinking": {"type": "enabled", "budget_tokens": budget}
            }),
        )
        .unwrap();
        let chat = upstream::build_request(OPENAI_CHAT, &request, "up", false).unwrap();
        assert_eq!(chat["reasoning_effort"], expected_effort, "budget {budget}");
        let responses = upstream::build_request(OPENAI_RESPONSES, &request, "up", false).unwrap();
        assert_eq!(
            responses["reasoning"]["effort"], expected_effort,
            "budget {budget}"
        );
        let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &request, "up", false).unwrap();
        assert_eq!(
            anthropic["thinking"],
            json!({"type": "enabled", "budget_tokens": budget})
        );
    }

    // 入口请求 effort 固定映射：medium/xhigh → high（预算 4096），Chat/Responses 入口一致。
    for raw in ["medium", "high", "xhigh"] {
        let chat_request = entry::parse_request(
            OPENAI_CHAT,
            &json!({
                "model": "m",
                "messages": [{"role": "user", "content": "hi"}],
                "reasoning_effort": raw
            }),
        )
        .unwrap();
        assert_eq!(
            chat_request
                .thinking
                .as_ref()
                .and_then(ThinkingConfig::effective_effort)
                .as_deref(),
            Some("high"),
            "chat entry effort {raw}"
        );
        let responses_request = entry::parse_request(
            OPENAI_RESPONSES,
            &json!({
                "model": "m",
                "input": "hi",
                "reasoning": {"effort": raw}
            }),
        )
        .unwrap();
        assert_eq!(
            responses_request
                .thinking
                .as_ref()
                .and_then(ThinkingConfig::effective_effort)
                .as_deref(),
            Some("high"),
            "responses entry effort {raw}"
        );
        let anthropic =
            upstream::build_request(ANTHROPIC_MESSAGES, &chat_request, "up", false).unwrap();
        assert_eq!(
            anthropic["thinking"],
            json!({"type": "enabled", "budget_tokens": 4096}),
            "effort {raw}"
        );
    }
    for (raw, expected_effort, expected_budget) in [
        ("minimal", "low", 1024),
        ("low", "low", 1024),
        ("max", "max", 16384),
        ("ultra", "max", 16384),
    ] {
        let request = entry::parse_request(
            OPENAI_CHAT,
            &json!({
                "model": "m",
                "messages": [{"role": "user", "content": "hi"}],
                "reasoning_effort": raw
            }),
        )
        .unwrap();
        let chat = upstream::build_request(OPENAI_CHAT, &request, "up", false).unwrap();
        assert_eq!(chat["reasoning_effort"], expected_effort, "effort {raw}");
        let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &request, "up", false).unwrap();
        assert_eq!(
            anthropic["thinking"],
            json!({"type": "enabled", "budget_tokens": expected_budget}),
            "effort {raw}"
        );
    }

    // disabled thinking 不下发思考参数。
    let disabled = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "thinking": {"type": "disabled"}
        }),
    )
    .unwrap();
    let chat = upstream::build_request(OPENAI_CHAT, &disabled, "up", false).unwrap();
    assert!(chat.get("reasoning_effort").is_none());
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &disabled, "up", false).unwrap();
    assert!(anthropic.get("thinking").is_none());
}

#[test]
fn anthropic_max_tokens_defaults_and_preserves_explicit_value() {
    let ir = ChatRequest {
        model: "m".to_owned(),
        messages: vec![Message::text(Role::User, "hi")],
        ..ChatRequest::default()
    };
    let body = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", false).unwrap();
    assert_eq!(body["max_tokens"], 1024);
    assert!(body.get("thinking").is_none());
    let mut with_max = ir.clone();
    with_max.max_tokens = Some(128);
    let body = upstream::build_request(ANTHROPIC_MESSAGES, &with_max, "up", false).unwrap();
    assert_eq!(body["max_tokens"], 128);
}

#[test]
fn model_selected_final_tier_preserves_medium_and_xhigh_upstream() {
    // BUG-079：模型最终所选档位（medium/xhigh）直接下发，不再被入口固定映射二次归一为 high。
    for (effort, chat_effort, budget) in [
        ("low", "low", 1024),
        ("medium", "medium", 2048),
        ("high", "high", 4096),
        ("xhigh", "xhigh", 8192),
        ("max", "max", 16384),
    ] {
        let ir = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            thinking: Some(ThinkingConfig::from_effort(effort)),
            ..ChatRequest::default()
        };
        let chat = upstream::build_request(OPENAI_CHAT, &ir, "up", false).unwrap();
        assert_eq!(chat["reasoning_effort"], chat_effort, "{effort}");
        let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "up", false).unwrap();
        assert_eq!(
            responses["reasoning"],
            json!({"effort": chat_effort}),
            "{effort}"
        );
        let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", false).unwrap();
        assert_eq!(
            anthropic["thinking"],
            json!({"type": "enabled", "budget_tokens": budget}),
            "{effort}"
        );
        assert_eq!(anthropic["max_tokens"], json!(budget + 1024), "{effort}");
        assert!(
            anthropic["thinking"]["budget_tokens"].as_i64().unwrap()
                < anthropic["max_tokens"].as_i64().unwrap(),
            "{effort}: budget_tokens must be < max_tokens"
        );
    }
}

#[test]
fn anthropic_thinking_budget_never_reaches_or_exceeds_max_tokens() {
    let build = |max_tokens: Option<i64>, thinking: ThinkingConfig| {
        let ir = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            max_tokens,
            thinking: Some(thinking),
            ..ChatRequest::default()
        };
        upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", false).unwrap()
    };

    // max_tokens <= 1024 无法容纳最小预算（1024）：省略 thinking，保留显式 max_tokens。
    for max_tokens in [64, 1024] {
        for thinking in [
            ThinkingConfig::from_effort("high"),
            ThinkingConfig::from_effort("medium"),
        ] {
            let body = build(Some(max_tokens), thinking);
            assert_eq!(body["max_tokens"], max_tokens);
            assert!(
                body.get("thinking").is_none(),
                "max_tokens={max_tokens}: {body}"
            );
        }
    }

    // 显式 max_tokens > 1024：budget 被钳制为 min(budget, max_tokens - 1)，且 >= 1024。
    for (max_tokens, effort, expected_budget) in [
        (2048, "high", 2047),
        (2048, "medium", 2047),
        (2048, "low", 1024),
        (4096, "high", 4095),
        (4096, "medium", 2048),
        (4096, "xhigh", 4095),
        (16384, "xhigh", 8192),
        (16384, "max", 16383),
        (32768, "max", 16384),
    ] {
        let body = build(Some(max_tokens), ThinkingConfig::from_effort(effort));
        assert_eq!(
            body["max_tokens"], max_tokens,
            "max_tokens={max_tokens} {effort}"
        );
        assert_eq!(
            body["thinking"],
            json!({"type": "enabled", "budget_tokens": expected_budget}),
            "max_tokens={max_tokens} {effort}"
        );
        let budget_tokens = body["thinking"]["budget_tokens"].as_i64().unwrap();
        assert!(
            (1024..max_tokens).contains(&budget_tokens),
            "max_tokens={max_tokens} {effort}: budget={budget_tokens}"
        );
    }
}

#[test]
fn three_by_three_request_matrix_from_entry_parse_to_upstream_build() {
    for entry_protocol in PROTOCOLS {
        let body = entry_request_fixture(entry_protocol);
        let ir = entry::parse_request(entry_protocol, &body)
            .unwrap_or_else(|err| panic!("{entry_protocol} parse failed: {err}"));
        assert_eq!(ir.system.as_deref(), Some("You are helpful."));
        assert_eq!(ir.max_tokens, Some(2048));
        assert!(ir.stream);
        assert!(ir
            .messages
            .iter()
            .all(|message| !message.content.is_empty()));

        for upstream_protocol in PROTOCOLS {
            if upstream_protocol == OPENAI_RESPONSES && !ir.stop.is_empty() {
                let err = upstream::build_request(upstream_protocol, &ir, "up-model", true)
                    .expect_err("responses upstream must reject stop");
                assert_eq!(
                    err,
                    ProtoError::UnsupportedCapability {
                        field: "stop".to_owned(),
                        protocol: OPENAI_RESPONSES.to_owned()
                    },
                    "{entry_protocol} -> {upstream_protocol}"
                );
                continue;
            }
            let built = upstream::build_request(upstream_protocol, &ir, "up-model", true)
                .unwrap_or_else(|err| {
                    panic!("{entry_protocol} -> {upstream_protocol} build failed: {err}")
                });
            assert_eq!(built["model"], "up-model");
            assert_eq!(built["stream"], true);
            match upstream_protocol {
                OPENAI_CHAT => {
                    assert_eq!(built["messages"][0]["role"], "system");
                    assert_eq!(built["messages"][0]["content"], "You are helpful.");
                    let messages = built["messages"].as_array().unwrap();
                    assert!(messages.iter().any(|message| {
                        message["role"] == "user" && message["content"] == "hello"
                    }));
                    let assistant = messages
                        .iter()
                        .find(|message| message["role"] == "assistant")
                        .expect("assistant message");
                    assert_eq!(assistant["tool_calls"][0]["id"], "call_1");
                    assert_eq!(
                        assistant["tool_calls"][0]["function"]["name"],
                        "get_weather"
                    );
                    let tool = messages
                        .iter()
                        .find(|message| message["role"] == "tool")
                        .unwrap_or_else(|| {
                            panic!("{entry_protocol} -> chat: missing role=tool message")
                        });
                    assert_eq!(tool["tool_call_id"], "call_1");
                    assert_eq!(tool["content"], "sunny");
                    assert!(
                        !messages.iter().any(|message| {
                            message["role"] == "user" && message["content"] == ""
                        }),
                        "{entry_protocol} -> chat: empty user message"
                    );
                    assert_eq!(built["max_tokens"], 2048);
                    assert_eq!(
                        built["stream_options"]["include_usage"], true,
                        "{entry_protocol} -> chat: stream_options"
                    );
                    if ir.stop.is_empty() {
                        assert!(built.get("stop").is_none());
                    } else {
                        assert_eq!(built["stop"], "END");
                    }
                    assert_eq!(built["reasoning_effort"], "low");
                    assert_eq!(built["tools"][0]["function"]["name"], "get_weather");
                }
                OPENAI_RESPONSES => {
                    assert_eq!(built["instructions"], "You are helpful.");
                    let input = built["input"].as_array().unwrap();
                    assert!(input.iter().any(|item| {
                        item["type"] == "message"
                            && item["role"] == "user"
                            && item["content"][0]["text"] == "hello"
                    }));
                    assert!(input.iter().any(|item| {
                        item["type"] == "function_call"
                            && item["call_id"] == "call_1"
                            && item["name"] == "get_weather"
                    }));
                    assert!(input.iter().any(|item| {
                        item["type"] == "function_call_output"
                            && item["call_id"] == "call_1"
                            && item["output"] == "sunny"
                    }));
                    assert_eq!(built["max_output_tokens"], 2048);
                    assert_eq!(built["reasoning"]["effort"], "low");
                    assert!(built.get("stop").is_none());
                    assert_eq!(built["tools"][0]["name"], "get_weather");
                }
                _ => {
                    assert_eq!(built["system"], "You are helpful.");
                    assert_eq!(built["max_tokens"], 2048);
                    if ir.stop.is_empty() {
                        assert!(built.get("stop_sequences").is_none());
                    } else {
                        assert_eq!(built["stop_sequences"], json!(["END"]));
                    }
                    assert_eq!(
                        built["thinking"],
                        json!({"type": "enabled", "budget_tokens": 1024})
                    );
                    let messages = built["messages"].as_array().unwrap();
                    let roles: Vec<&str> = messages
                        .iter()
                        .map(|message| message["role"].as_str().unwrap())
                        .collect();
                    assert_eq!(roles, vec!["user", "assistant", "user"]);
                    assert_eq!(messages[0]["content"][0]["text"], "hello");
                    assert_eq!(messages[1]["content"][0]["type"], "tool_use");
                    assert_eq!(messages[1]["content"][0]["id"], "call_1");
                    assert_eq!(messages[2]["content"][0]["type"], "tool_result");
                    assert_eq!(messages[2]["content"][0]["tool_use_id"], "call_1");
                    assert_eq!(messages[2]["content"][0]["content"], "sunny");
                    assert!(
                        messages.iter().all(|message| {
                            message["content"]
                                .as_array()
                                .is_some_and(|blocks| !blocks.is_empty())
                        }),
                        "{entry_protocol} -> anthropic: empty message"
                    );
                }
            }
        }
    }
}

#[test]
fn anthropic_tool_result_splits_into_tool_messages_preserving_order() {
    let body = json!({
        "model": "m",
        "max_tokens": 1024,
        "messages": [
            {"role": "user", "content": [{"type": "text", "text": "before"}]},
            {"role": "assistant", "content": [{"type": "tool_use", "id": "call_1", "name": "f", "input": {}}]},
            {"role": "user", "content": [
                {"type": "text", "text": "note"},
                {"type": "tool_result", "tool_use_id": "call_1", "content": "result"},
                {"type": "text", "text": "after"}
            ]}
        ]
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &body).unwrap();
    let roles: Vec<Role> = ir.messages.iter().map(|message| message.role).collect();
    assert_eq!(
        roles,
        vec![
            Role::User,
            Role::Assistant,
            Role::User,
            Role::Tool,
            Role::User
        ]
    );
    assert_eq!(ir.messages[2].text_content(), "note");
    assert_eq!(ir.messages[4].text_content(), "after");
    assert!(matches!(
        &ir.messages[3].content[0],
        ContentBlock::ToolResult { tool_use_id, content, .. }
            if tool_use_id == "call_1" && content == "result"
    ));

    // 纯 tool_result 的 user 消息不产生空 user 消息。
    let only_tool = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "call_1", "content": "ok"}
            ]}]
        }),
    )
    .unwrap();
    assert_eq!(only_tool.messages.len(), 1);
    assert_eq!(only_tool.messages[0].role, Role::Tool);

    // Chat 上游即使收到混在 user 消息里的 ToolResult 也防御性拆出 role=tool。
    let mixed = ChatRequest {
        model: "m".to_owned(),
        messages: vec![
            Message::new(
                Role::User,
                vec![
                    ContentBlock::text("note"),
                    ContentBlock::tool_result("call_1", "result", false),
                    ContentBlock::text("after"),
                ],
            ),
            Message::new(
                Role::User,
                vec![ContentBlock::tool_result("call_2", "second", false)],
            ),
        ],
        ..ChatRequest::default()
    };
    let chat = upstream::build_request(OPENAI_CHAT, &mixed, "up", false).unwrap();
    let messages = chat["messages"].as_array().unwrap();
    let summary: Vec<(String, Value)> = messages
        .iter()
        .map(|message| {
            (
                message["role"].as_str().unwrap().to_owned(),
                message["content"].clone(),
            )
        })
        .collect();
    assert_eq!(summary.len(), 4);
    assert_eq!(summary[0], ("user".to_owned(), json!("note")));
    assert_eq!(summary[1].0, "tool");
    assert_eq!(messages[1]["tool_call_id"], "call_1");
    assert_eq!(summary[2], ("user".to_owned(), json!("after")));
    assert_eq!(summary[3].0, "tool");
    assert_eq!(messages[3]["tool_call_id"], "call_2");
}

#[test]
fn chat_stream_options_injected_and_explicit_extra_preserved() {
    let ir = sample_request_ir(false);
    let stream = upstream::build_request(OPENAI_CHAT, &ir, "up", true).unwrap();
    assert_eq!(
        stream["stream_options"],
        json!({"include_usage": true}),
        "stream=true must request usage"
    );
    let non_stream = upstream::build_request(OPENAI_CHAT, &ir, "up", false).unwrap();
    assert!(non_stream.get("stream_options").is_none());

    // 显式 stream_options 保留自定义字段并补齐 include_usage。
    let parsed = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "stream": true,
            "stream_options": {"include_usage": false, "custom": "keep"}
        }),
    )
    .unwrap();
    assert!(parsed.extra.contains_key("stream_options"));
    let built = upstream::build_request(OPENAI_CHAT, &parsed, "up", true).unwrap();
    assert_eq!(
        built["stream_options"],
        json!({"include_usage": true, "custom": "keep"})
    );
}

#[test]
fn canonical_builders_reject_extra_fields_with_unsupported_capability() {
    let cases = [
        (
            OPENAI_CHAT,
            json!({
                "model": "m",
                "messages": [{"role": "user", "content": "hi"}],
                "response_format": {"type": "json_schema", "json_schema": {"name": "x"}}
            }),
            "response_format",
        ),
        (
            OPENAI_RESPONSES,
            json!({
                "model": "m",
                "input": "hi",
                "text": {"format": {"type": "json_schema"}}
            }),
            "text",
        ),
        (
            ANTHROPIC_MESSAGES,
            json!({
                "model": "m",
                "max_tokens": 64,
                "messages": [{"role": "user", "content": "hi"}],
                "top_k": 5
            }),
            "top_k",
        ),
        (
            ANTHROPIC_MESSAGES,
            json!({
                "model": "m",
                "max_tokens": 64,
                "messages": [{"role": "user", "content": "hi"}],
                "metadata": {"user_id": "u1"}
            }),
            "metadata",
        ),
    ];
    for (entry_protocol, body, expected_field) in cases {
        let ir = entry::parse_request(entry_protocol, &body).unwrap();
        assert!(
            ir.extra.contains_key(expected_field),
            "{entry_protocol}: {expected_field} should be collected into extra"
        );
        for upstream_protocol in PROTOCOLS {
            let err = upstream::build_request(upstream_protocol, &ir, "up", false)
                .expect_err("extra field must be rejected");
            assert_eq!(
                err,
                ProtoError::UnsupportedCapability {
                    field: expected_field.to_owned(),
                    protocol: upstream_protocol.to_owned()
                },
                "{entry_protocol} -> {upstream_protocol}"
            );
        }
    }
}

#[test]
fn rendered_response_keeps_usage_raw_on_ir() {
    let (fixture, _, _) = upstream_response_fixture(OPENAI_RESPONSES);
    let parsed: ChatResponse = upstream::parse_response(OPENAI_RESPONSES, &fixture).unwrap();
    let raw_usage = parsed.usage_raw.clone();
    let rendered = entry::render_response(OPENAI_CHAT, &parsed).unwrap();
    assert_eq!(rendered["usage"]["prompt_tokens"], 200);
    // 渲染不修改 IR 原始 usage。
    assert_eq!(parsed.usage_raw, raw_usage);
    assert_eq!(parsed.usage_raw["custom"]["keep"], "responses");
}
