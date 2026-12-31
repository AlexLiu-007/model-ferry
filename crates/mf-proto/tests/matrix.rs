//! REQ-041 mf-proto 金标准测试：3×3 入口/上游矩阵（非流式 + 流式）、映射、usage 原始捕获、
//! 错误格式与能力不支持明确报错。

use mf_proto::capabilities::check_request;
use mf_proto::entry;
use mf_proto::error::{ProtoError, ProtocolError};
use mf_proto::ir::{
    ChatRequest, ChatResponse, ContentBlock, FinishReason, Message, ResponseFormat, Role,
    ServiceTier, StreamEvent, SystemBlock, ThinkingConfig, Tool, ToolChoice, ToolKind,
    ANTHROPIC_MESSAGES, OPENAI_CHAT, OPENAI_RESPONSES,
};
use mf_proto::upstream;
use serde_json::{json, Value};

const PROTOCOLS: [&str; 3] = [OPENAI_CHAT, OPENAI_RESPONSES, ANTHROPIC_MESSAGES];

fn sample_request_ir(include_stop: bool) -> ChatRequest {
    ChatRequest {
        model: "alias-model".to_owned(),
        system: vec![SystemBlock::new("You are helpful.")],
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
            original_name: None,
            namespace: None,
            kind: ToolKind::Function,
            description: Some("Get weather".to_owned()),
            parameters: json!({"type": "object", "properties": {"city": {"type": "string"}}}),
            cache_control: None,
            strict: None,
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
        assert_eq!(ir.system.len(), 1, "{protocol}");
        assert_eq!(ir.system[0].text, "You are helpful.", "{protocol}");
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
                ContentBlock::ToolUse {
                    id, name, input, ..
                } if id == "call_1" && name == "get_weather" && input["city"] == "Paris"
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
    let built = upstream::build_request_with_report(OPENAI_RESPONSES, &ir, "up-model", true)
        .expect("responses upstream drops unsupported stop");
    assert!(built.body.get("stop").is_none());
    assert_eq!(built.dropped_fields, vec!["stop".to_owned()]);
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
        let (cache_read, cache_write) = match upstream_protocol {
            OPENAI_RESPONSES => (5, 0),
            ANTHROPIC_MESSAGES => (7, 0),
            _ => (0, 0),
        };
        let (total_input, anthropic_input) = if upstream_protocol == ANTHROPIC_MESSAGES {
            (expected_prompt + cache_read + cache_write, expected_prompt)
        } else {
            (
                expected_prompt,
                (expected_prompt - cache_read - cache_write).max(0),
            )
        };
        assert_eq!(parsed.finish_reason, FinishReason::ToolCalls);
        assert_eq!(parsed.content.len(), 3, "{upstream_protocol}");
        assert!(matches!(
            &parsed.content[0],
            ContentBlock::Thinking { thinking, .. } if thinking == "think"
        ));
        assert!(matches!(
            &parsed.content[1],
            ContentBlock::Text { text, .. } if text == "hi there"
        ));
        assert!(matches!(
            &parsed.content[2],
            ContentBlock::ToolUse {
                id, name, input, ..
            } if id == "call_9" && name == "get_weather" && input["city"] == "Paris"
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
                    assert_eq!(rendered["usage"]["prompt_tokens"], total_input);
                    assert_eq!(rendered["usage"]["completion_tokens"], expected_completion);
                    assert_eq!(
                        rendered["usage"]["total_tokens"],
                        total_input + expected_completion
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
                    assert_eq!(rendered["usage"]["input_tokens"], total_input);
                    assert_eq!(rendered["usage"]["output_tokens"], expected_completion);
                    if upstream_protocol == ANTHROPIC_MESSAGES {
                        assert_eq!(
                            rendered["usage"]["input_tokens_details"]["cached_tokens"],
                            cache_read
                        );
                        assert_eq!(
                            rendered["usage"]["input_tokens_details"]["cache_write_tokens"],
                            cache_write
                        );
                    }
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
                    assert_eq!(rendered["usage"]["input_tokens"], anthropic_input);
                    assert_eq!(rendered["usage"]["output_tokens"], expected_completion);
                    assert_eq!(rendered["usage"]["cache_read_input_tokens"], cache_read);
                    assert_eq!(
                        rendered["usage"]["cache_creation_input_tokens"],
                        cache_write
                    );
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
        let (cache_read, cache_write) = match upstream_protocol {
            ANTHROPIC_MESSAGES => (7, 0),
            _ => (0, 0),
        };
        let (total_input, anthropic_input) = if upstream_protocol == ANTHROPIC_MESSAGES {
            (expected_prompt + cache_read + cache_write, expected_prompt)
        } else {
            (
                expected_prompt,
                (expected_prompt - cache_read - cache_write).max(0),
            )
        };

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
                    assert_eq!(usage["prompt_tokens"], total_input);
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
                    assert_eq!(completed["usage"]["input_tokens"], total_input);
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
                    assert_eq!(message_delta["usage"]["input_tokens"], anthropic_input);
                    assert_eq!(message_delta["usage"]["output_tokens"], expected_completion);
                    assert_eq!(
                        message_delta["usage"]["cache_read_input_tokens"],
                        cache_read
                    );
                    assert_eq!(
                        message_delta["usage"]["cache_creation_input_tokens"],
                        cache_write
                    );
                }
            }
        }
    }
}

#[test]
fn usage_mapping_preserves_cache_and_reasoning_both_directions() {
    let responses_raw = json!({
        "input_tokens": 7431,
        "output_tokens": 350,
        "total_tokens": 7781,
        "input_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 7428},
        "output_tokens_details": {"reasoning_tokens": 61}
    });
    let anthropic = mf_proto::ir::map_usage_for(ANTHROPIC_MESSAGES, &responses_raw);
    assert_eq!(anthropic["input_tokens"], 3);
    assert_eq!(anthropic["output_tokens"], 350);
    assert_eq!(anthropic["cache_creation_input_tokens"], 7428);
    assert_eq!(anthropic["cache_read_input_tokens"], 0);
    assert_eq!(anthropic["output_tokens_details"]["thinking_tokens"], 61);

    let anthropic_raw = json!({
        "input_tokens": 3,
        "output_tokens": 350,
        "cache_creation_input_tokens": 7428,
        "cache_read_input_tokens": 100,
        "cache_creation": {
            "ephemeral_5m_input_tokens": 7428,
            "ephemeral_1h_input_tokens": 0
        },
        "output_tokens_details": {"thinking_tokens": 61},
        "service_tier": "standard"
    });
    let responses = mf_proto::ir::map_usage_for(OPENAI_RESPONSES, &anthropic_raw);
    assert_eq!(responses["input_tokens"], 7531);
    assert_eq!(responses["output_tokens"], 350);
    assert_eq!(responses["total_tokens"], 7881);
    assert_eq!(responses["input_tokens_details"]["cached_tokens"], 100);
    assert_eq!(
        responses["input_tokens_details"]["cache_write_tokens"],
        7428
    );
    assert_eq!(
        responses["input_tokens_details"]["cache_write_tokens_details"]["ttl_30m_tokens"],
        7428
    );
    assert_eq!(responses["output_tokens_details"]["reasoning_tokens"], 61);
    assert_eq!(responses["service_tier"], "standard");

    let chat = mf_proto::ir::map_usage_for(OPENAI_CHAT, &anthropic_raw);
    assert_eq!(chat["prompt_tokens"], 7531);
    assert_eq!(chat["prompt_tokens_details"]["cached_tokens"], 100);
    assert_eq!(chat["prompt_tokens_details"]["cache_write_tokens"], 7428);
    assert_eq!(chat["completion_tokens_details"]["reasoning_tokens"], 61);

    let from_chat = mf_proto::ir::map_usage_for(
        OPENAI_RESPONSES,
        &json!({
            "prompt_tokens": 100,
            "completion_tokens": 20,
            "total_tokens": 120,
            "prompt_tokens_details": {"cached_tokens": 40, "cache_write_tokens": 10},
            "completion_tokens_details": {"reasoning_tokens": 5}
        }),
    );
    assert_eq!(from_chat["input_tokens"], 100);
    assert_eq!(from_chat["input_tokens_details"]["cached_tokens"], 40);
    assert_eq!(from_chat["output_tokens_details"]["reasoning_tokens"], 5);

    let from_responses = mf_proto::ir::map_usage_for(
        OPENAI_CHAT,
        &json!({
            "input_tokens": 100,
            "output_tokens": 20,
            "total_tokens": 120,
            "input_tokens_details": {"cached_tokens": 40, "cache_write_tokens": 10},
            "output_tokens_details": {"reasoning_tokens": 5}
        }),
    );
    assert_eq!(from_responses["prompt_tokens"], 100);
    assert_eq!(from_responses["prompt_tokens_details"]["cached_tokens"], 40);
    assert_eq!(
        from_responses["completion_tokens_details"]["reasoning_tokens"],
        5
    );

    let mut encoder = entry::build_encoder(ANTHROPIC_MESSAGES, "gpt-6-2-sol").unwrap();
    let mut rendered = String::new();
    rendered.push_str(&encoder.encode(&StreamEvent::ContentDelta { text: "hi".into() }));
    rendered.push_str(&encoder.encode(&StreamEvent::Usage(responses_raw)));
    rendered.push_str(&encoder.finish());
    let frames = parse_frames(&rendered);
    let message_delta = frames
        .iter()
        .find(|(event, _)| event.as_deref() == Some("message_delta"))
        .expect("message_delta")
        .1
        .clone();
    assert_eq!(message_delta["usage"]["input_tokens"], 3);
    assert_eq!(message_delta["usage"]["output_tokens"], 350);
    assert_eq!(message_delta["usage"]["cache_creation_input_tokens"], 7428);
    assert_eq!(message_delta["usage"]["cache_read_input_tokens"], 0);
    assert_eq!(
        message_delta["usage"]["output_tokens_details"]["thinking_tokens"],
        61
    );
}

#[test]
fn anthropic_system_messages_preserve_order_and_cache_control() {
    let body = json!({
        "model": "gpt-6-2-sol",
        "system": [
            {
                "type": "text",
                "text": "top-level system",
                "cache_control": {"type": "ephemeral", "ttl": "5m"}
            }
        ],
        "messages": [
            {"role": "user", "content": "hello"},
            {"role": "system", "content": "in-message system"},
            {
                "role": "system",
                "content": [{
                    "type": "text",
                    "text": "cached system block",
                    "cache_control": {"type": "ephemeral"}
                }]
            },
            {"role": "user", "content": "follow up"}
        ],
        "max_tokens": 1024
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &body).unwrap();
    assert_eq!(ir.system.len(), 1);
    assert_eq!(ir.system[0].text, "top-level system");
    assert_eq!(
        ir.messages
            .iter()
            .map(|message| message.role)
            .collect::<Vec<_>>(),
        vec![Role::User, Role::System, Role::System, Role::User]
    );
    assert_eq!(ir.messages[1].text_content(), "in-message system");
    assert!(matches!(
        &ir.messages[2].content[0],
        ContentBlock::Text {
            cache_control: Some(_),
            ..
        }
    ));
    assert_eq!(ir.prompt_cache_options, Some(json!({"mode": "explicit"})));

    // Responses 上游按原顺序输出 developer / user 消息；缓存断点保留。
    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "gpt-6.2-sol", false).unwrap();
    assert!(responses.get("instructions").is_none());
    assert_eq!(responses["input"][0]["role"], "developer");
    assert_eq!(
        responses["input"][0]["content"][0]["text"],
        "top-level system"
    );
    assert_eq!(responses["input"][1]["role"], "user");
    assert_eq!(responses["input"][1]["content"][0]["text"], "hello");
    assert_eq!(responses["input"][2]["role"], "developer");
    assert_eq!(
        responses["input"][2]["content"][0]["text"],
        "in-message system"
    );
    assert_eq!(responses["input"][3]["role"], "developer");
    assert_eq!(
        responses["input"][3]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit"})
    );
    assert_eq!(responses["input"][4]["role"], "user");
    assert_eq!(responses["input"][4]["content"][0]["text"], "follow up");

    // Anthropic 上游按原顺序保留顶层 system 与消息内 system。
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "claude", false).unwrap();
    assert_eq!(anthropic["system"][0]["text"], "top-level system");
    assert_eq!(anthropic["messages"][0]["role"], "user");
    assert_eq!(anthropic["messages"][1]["role"], "system");
    assert_eq!(
        anthropic["messages"][1]["content"][0]["text"],
        "in-message system"
    );
    assert_eq!(
        anthropic["messages"][1]["content"][1]["text"],
        "cached system block"
    );
    assert_eq!(anthropic["messages"][2]["role"], "user");
}

#[test]
fn metadata_round_trips_across_protocols() {
    let metadata = json!({"user_id": "u-123", "trace": "abc"});
    let anthropic = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "gpt-6-2-sol",
            "max_tokens": 64,
            "metadata": metadata,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .unwrap();
    assert!(!anthropic.extra.contains_key("metadata"));
    assert_eq!(
        anthropic
            .metadata
            .as_ref()
            .map(|map| Value::Object(map.clone())),
        Some(metadata.clone())
    );
    for upstream_protocol in PROTOCOLS {
        let built = upstream::build_request(upstream_protocol, &anthropic, "up", false).unwrap();
        match upstream_protocol {
            OPENAI_CHAT => {
                // OpenAI Chat 默认 store=false，metadata 非法时不静默开启存储。
                assert!(
                    built.get("metadata").is_none(),
                    "chat must omit metadata when store is not enabled: {built}"
                );
                assert!(built.get("store").is_none(), "{built}");
            }
            OPENAI_RESPONSES => {
                assert_eq!(built["metadata"], metadata, "{upstream_protocol}");
                assert_eq!(built["store"], json!(true), "{upstream_protocol}");
            }
            _ => assert_eq!(built["metadata"], metadata, "{upstream_protocol}"),
        }
    }

    let chat = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": metadata
        }),
    )
    .unwrap();
    let responses = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "metadata": metadata
        }),
    )
    .unwrap();
    for (protocol, ir) in [(OPENAI_CHAT, &chat), (OPENAI_RESPONSES, &responses)] {
        assert!(!ir.extra.contains_key("metadata"), "{protocol}");
        let anthropic_built = upstream::build_request(ANTHROPIC_MESSAGES, ir, "up", false).unwrap();
        assert_eq!(anthropic_built["metadata"], metadata, "{protocol}");
        // 未显式设置 store 时 Responses 上游按默认值显式补 store=true 并保留 metadata。
        let responses_built = upstream::build_request(OPENAI_RESPONSES, ir, "up", false).unwrap();
        assert_eq!(responses_built["store"], json!(true), "{protocol}");
        assert_eq!(responses_built["metadata"], metadata, "{protocol}");
        // Chat 上游默认 store=false：不携带 metadata，避免上游 400。
        let chat_built = upstream::build_request(OPENAI_CHAT, ir, "up", false).unwrap();
        assert!(chat_built.get("metadata").is_none(), "{protocol}");
        assert!(chat_built.get("store").is_none(), "{protocol}");
    }

    // Chat 显式 store=true 时 metadata 与 store 一并下发；store=false/缺省不发送 metadata。
    let chat_stored = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": metadata,
            "store": true
        }),
    )
    .unwrap();
    assert_eq!(chat_stored.store, Some(true));
    let chat_stored_built =
        upstream::build_request(OPENAI_CHAT, &chat_stored, "up", false).unwrap();
    assert_eq!(chat_stored_built["store"], json!(true));
    assert_eq!(chat_stored_built["metadata"], metadata);
    let chat_stored_responses =
        upstream::build_request(OPENAI_RESPONSES, &chat_stored, "up", false).unwrap();
    assert_eq!(chat_stored_responses["store"], json!(true));
    assert_eq!(chat_stored_responses["metadata"], metadata);
    let chat_unstored = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": metadata,
            "store": false
        }),
    )
    .unwrap();
    assert_eq!(chat_unstored.store, Some(false));
    let chat_unstored_built =
        upstream::build_request(OPENAI_CHAT, &chat_unstored, "up", false).unwrap();
    assert_eq!(chat_unstored_built["store"], json!(false));
    assert!(chat_unstored_built.get("metadata").is_none());
    let chat_default_built = upstream::build_request(OPENAI_CHAT, &chat, "up", false).unwrap();
    assert!(chat_default_built.get("store").is_none());
    assert!(chat_default_built.get("metadata").is_none());

    // Responses store=false 时保持不落库，metadata 丢弃；Anthropic 上游无 store 语义仍保留 metadata。
    let responses_unstored = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "metadata": metadata,
            "store": false
        }),
    )
    .unwrap();
    assert_eq!(responses_unstored.store, Some(false));
    let responses_unstored_built =
        upstream::build_request(OPENAI_RESPONSES, &responses_unstored, "up", false).unwrap();
    assert_eq!(responses_unstored_built["store"], json!(false));
    assert!(responses_unstored_built.get("metadata").is_none());
    let responses_unstored_chat =
        upstream::build_request(OPENAI_CHAT, &responses_unstored, "up", false).unwrap();
    assert_eq!(responses_unstored_chat["store"], json!(false));
    assert!(responses_unstored_chat.get("metadata").is_none());
    let responses_unstored_anth =
        upstream::build_request(ANTHROPIC_MESSAGES, &responses_unstored, "up", false).unwrap();
    assert_eq!(responses_unstored_anth["metadata"], metadata);
    assert!(responses_unstored_anth.get("store").is_none());

    let null_metadata = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": null
        }),
    )
    .unwrap();
    assert!(null_metadata.metadata.is_none());
    let built = upstream::build_request(OPENAI_RESPONSES, &null_metadata, "up", false).unwrap();
    assert!(built.get("metadata").is_none());
    assert!(built.get("store").is_none());

    let invalid = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "metadata": "u-123"
        }),
    )
    .unwrap_err();
    assert!(matches!(
        &invalid,
        ProtoError::InvalidRequest(message) if message.contains("metadata")
    ));
    for protocol in [OPENAI_CHAT, OPENAI_RESPONSES] {
        let body = if protocol == OPENAI_CHAT {
            json!({
                "model": "m",
                "messages": [{"role": "user", "content": "hi"}],
                "store": "yes"
            })
        } else {
            json!({"model": "m", "input": "hi", "store": "yes"})
        };
        let invalid_store = entry::parse_request(protocol, &body).unwrap_err();
        assert!(
            matches!(
                &invalid_store,
                ProtoError::InvalidRequest(message) if message.contains("store")
            ),
            "{protocol}: {invalid_store:?}"
        );
    }
}

#[test]
fn claude_code_request_fields_parse_and_map() {
    let body = json!({
        "model": "gpt-6-2-sol",
        "max_tokens": 128000,
        "stream": true,
        "system": [
            {"type": "text", "text": "billing header"},
            {
                "type": "text",
                "text": "agent prompt",
                "cache_control": {"type": "ephemeral"}
            }
        ],
        "thinking": {"type": "adaptive", "display": "omitted"},
        "output_config": {"effort": "medium"},
        "context_management": {
            "edits": [{"type": "clear_thinking_20251015", "keep": "all"}]
        },
        "metadata": {"user_id": "{\"session_id\":\"s1\"}"},
        "safeguards": [{"type": "dangerous_tool_use"}],
        "messages": [
            {"role": "user", "content": [{"type": "text", "text": "hello"}]},
            {"role": "system", "content": "# Environment\ncwd=/tmp"},
            {"role": "system", "content": "", "output_config": {"effort": "low"}}
        ],
        "tools": [{
            "name": "Bash",
            "description": "run command",
            "input_schema": {"type": "object", "properties": {}},
            "strict": true
        }],
        "tool_choice": {"type": "auto", "disable_parallel_tool_use": true}
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &body).unwrap();
    assert!(ir.extra.is_empty(), "{:?}", ir.extra);
    assert_eq!(
        ir.thinking
            .as_ref()
            .and_then(|thinking| thinking.effort.as_deref()),
        Some("low")
    );
    assert_eq!(ir.parallel_tool_calls, Some(false));
    assert_eq!(ir.tools[0].strict, Some(true));
    assert_eq!(
        ir.metadata
            .as_ref()
            .and_then(|metadata| metadata.get("user_id"))
            .and_then(Value::as_str),
        Some("{\"session_id\":\"s1\"}")
    );
    assert_eq!(
        ir.messages
            .iter()
            .map(|message| message.role)
            .collect::<Vec<_>>(),
        vec![Role::User, Role::System]
    );

    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "gpt-6.2-sol", true).unwrap();
    assert_eq!(responses["max_output_tokens"], 128000);
    assert_eq!(responses["metadata"]["user_id"], "{\"session_id\":\"s1\"}");
    // Anthropic -> Responses：带 metadata 时显式 store=true，避免严格上游校验失败。
    assert_eq!(responses["store"], json!(true));
    assert_eq!(responses["reasoning"]["effort"], "low");
    assert_eq!(responses["parallel_tool_calls"], false);
    assert_eq!(responses["tools"][0]["strict"], true);
    assert_eq!(responses["stream"], true);
    assert!(responses.get("context_management").is_none());
    assert!(responses.get("output_config").is_none());
    assert!(responses.get("safeguards").is_none());
    assert_eq!(responses["input"][0]["role"], "developer");
    assert_eq!(responses["input"][1]["role"], "user");
    assert_eq!(responses["input"][2]["role"], "developer");
    assert_eq!(
        responses["input"][2]["content"][0]["text"],
        "# Environment\ncwd=/tmp"
    );

    let chat = upstream::build_request(OPENAI_CHAT, &ir, "gpt-6.2-sol", true).unwrap();
    assert_eq!(chat["reasoning_effort"], "low");
    assert_eq!(chat["parallel_tool_calls"], false);
    assert_eq!(chat["tools"][0]["function"]["strict"], true);
    // Anthropic -> Chat：未开启 store 时不发送 metadata（否则上游 400）。
    assert!(chat.get("metadata").is_none());
    assert!(chat.get("store").is_none());
    assert_eq!(chat["messages"][0]["role"], "system");
    assert!(chat["messages"].as_array().unwrap().iter().any(|message| {
        message["role"] == "system"
            && message["content"]
                .as_str()
                .is_some_and(|content| content.contains("# Environment"))
    }));

    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "claude", true).unwrap();
    assert_eq!(anthropic["metadata"]["user_id"], "{\"session_id\":\"s1\"}");
    assert_eq!(anthropic["tools"][0]["strict"], true);
    assert_eq!(
        anthropic["tool_choice"],
        json!({"type": "auto", "disable_parallel_tool_use": true})
    );
    assert_eq!(anthropic["messages"][1]["role"], "system");
    assert_eq!(
        anthropic["messages"][1]["content"][0]["text"],
        "# Environment\ncwd=/tmp"
    );
}

#[test]
fn anthropic_thinking_sanitizes_sampling_and_drops_forced_tool_choice() {
    let base = ChatRequest {
        model: "alias".to_owned(),
        messages: vec![Message::text(Role::User, "hi")],
        max_tokens: Some(8192),
        thinking: Some(ThinkingConfig::from_effort("high")),
        temperature: Some(0.5),
        top_p: Some(0.9),
        top_k: Some(20),
        tools: vec![Tool {
            name: "lookup".to_owned(),
            original_name: None,
            namespace: None,
            kind: ToolKind::Function,
            description: None,
            parameters: json!({"type": "object", "properties": {}}),
            cache_control: None,
            strict: None,
        }],
        tool_choice: Some(ToolChoice::Auto),
        ..ChatRequest::default()
    };
    let built =
        upstream::build_request_with_report(ANTHROPIC_MESSAGES, &base, "claude", false).unwrap();
    assert!(built.body.get("temperature").is_none());
    assert!(built.body.get("top_p").is_none());
    assert!(built.body.get("top_k").is_none());
    assert_eq!(built.body["thinking"]["type"], "enabled");
    assert_eq!(built.body["thinking"]["budget_tokens"], 4096);
    assert_eq!(
        built.dropped_fields,
        vec![
            "temperature".to_owned(),
            "top_p".to_owned(),
            "top_k".to_owned()
        ]
    );

    let mut high_top_p = base.clone();
    high_top_p.top_p = Some(0.97);
    let built =
        upstream::build_request_with_report(ANTHROPIC_MESSAGES, &high_top_p, "claude", false)
            .unwrap();
    assert_eq!(built.body["top_p"], 0.97);
    assert!(built.body.get("temperature").is_none());
    assert!(built.body.get("top_k").is_none());
    assert_eq!(
        built.dropped_fields,
        vec!["temperature".to_owned(), "top_k".to_owned()]
    );

    let mut disabled = base.clone();
    disabled.thinking = Some(ThinkingConfig::disabled());
    let built = upstream::build_request(ANTHROPIC_MESSAGES, &disabled, "claude", false).unwrap();
    assert_eq!(built["temperature"], 0.5);
    assert_eq!(built["top_p"], 0.9);
    assert_eq!(built["top_k"], 20);
    assert!(built.get("thinking").is_none());

    for choice in [
        ToolChoice::Required,
        ToolChoice::Tool {
            name: "lookup".to_owned(),
        },
    ] {
        let mut forced = base.clone();
        forced.top_k = None;
        forced.tool_choice = Some(choice);
        assert_eq!(
            check_request(&forced, OPENAI_CHAT, ANTHROPIC_MESSAGES),
            Err(ProtoError::UnsupportedCapability {
                field: "tool_choice".to_owned(),
                protocol: ANTHROPIC_MESSAGES.to_owned(),
            })
        );
        let built =
            upstream::build_request_with_report(ANTHROPIC_MESSAGES, &forced, "claude", false)
                .unwrap();
        assert!(built.body.get("tool_choice").is_none());
        assert!(built.dropped_fields.contains(&"tool_choice".to_owned()));
        forced.max_tokens = Some(1024);
        assert!(check_request(&forced, OPENAI_CHAT, ANTHROPIC_MESSAGES).is_ok());
        let built = upstream::build_request(ANTHROPIC_MESSAGES, &forced, "claude", false).unwrap();
        assert!(built.get("thinking").is_none());
        assert!(built.get("tool_choice").is_some());
    }
}

#[test]
fn structured_outputs_translate_across_protocols() {
    let schema = json!({
        "type": "object",
        "properties": {"answer": {"type": "string"}},
        "required": ["answer"],
        "additionalProperties": false
    });

    let anthropic = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "output_config": {
                "effort": "high",
                "format": {"type": "json_schema", "schema": schema}
            }
        }),
    )
    .unwrap();
    assert_eq!(
        anthropic
            .thinking
            .as_ref()
            .and_then(|thinking| thinking.effort.as_deref()),
        Some("high")
    );
    assert!(matches!(
        anthropic.response_format.as_ref(),
        Some(ResponseFormat::JsonSchema { name, strict: Some(true), .. }) if name == "response"
    ));

    let responses = upstream::build_request(OPENAI_RESPONSES, &anthropic, "up", false).unwrap();
    assert_eq!(responses["text"]["format"]["type"], "json_schema");
    assert_eq!(responses["text"]["format"]["name"], "response");
    assert_eq!(responses["text"]["format"]["schema"], schema);
    assert_eq!(responses["text"]["format"]["strict"], true);
    let chat = upstream::build_request(OPENAI_CHAT, &anthropic, "up", false).unwrap();
    assert_eq!(chat["response_format"]["type"], "json_schema");
    assert_eq!(chat["response_format"]["json_schema"]["name"], "response");
    assert_eq!(chat["response_format"]["json_schema"]["schema"], schema);
    assert_eq!(chat["response_format"]["json_schema"]["strict"], true);
    let anthropic_upstream =
        upstream::build_request(ANTHROPIC_MESSAGES, &anthropic, "up", false).unwrap();
    assert_eq!(
        anthropic_upstream["output_config"]["format"],
        json!({"type": "json_schema", "schema": schema})
    );

    // Chat response_format → Responses text.format / Anthropic output_config.format
    let chat_request = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "answer",
                    "description": "structured answer",
                    "schema": schema,
                    "strict": true
                }
            }
        }),
    )
    .unwrap();
    let to_responses =
        upstream::build_request(OPENAI_RESPONSES, &chat_request, "up", false).unwrap();
    assert_eq!(to_responses["text"]["format"]["name"], "answer");
    assert_eq!(
        to_responses["text"]["format"]["description"],
        "structured answer"
    );
    assert_eq!(to_responses["text"]["format"]["strict"], true);
    let to_anthropic =
        upstream::build_request(ANTHROPIC_MESSAGES, &chat_request, "up", false).unwrap();
    assert_eq!(to_anthropic["output_config"]["format"]["schema"], schema);

    // Responses text.format → Chat response_format
    let responses_request = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "text": {
                "format": {
                    "type": "json_schema",
                    "name": "resp",
                    "schema": schema,
                    "strict": true
                }
            }
        }),
    )
    .unwrap();
    let to_chat = upstream::build_request(OPENAI_CHAT, &responses_request, "up", false).unwrap();
    assert_eq!(to_chat["response_format"]["json_schema"]["name"], "resp");
    assert_eq!(to_chat["response_format"]["json_schema"]["strict"], true);
    let to_anthropic =
        upstream::build_request(ANTHROPIC_MESSAGES, &responses_request, "up", false).unwrap();
    assert_eq!(to_anthropic["output_config"]["format"]["schema"], schema);

    // json_object 无法无损映射到 Anthropic（显式 unsupported_capability）。
    let json_object = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "response_format": {"type": "json_object"}
        }),
    )
    .unwrap();
    let to_responses =
        upstream::build_request(OPENAI_RESPONSES, &json_object, "up", false).unwrap();
    assert_eq!(
        to_responses["text"]["format"],
        json!({"type": "json_object"})
    );
    let to_anthropic =
        upstream::build_request_with_report(ANTHROPIC_MESSAGES, &json_object, "up", false).unwrap();
    assert!(to_anthropic.body.get("output_config").is_none());
    assert_eq!(
        to_anthropic.dropped_fields,
        vec!["response_format".to_owned()]
    );

    // Responses text.verbosity 作为兼容提示接受合法档位，非法档位显式报错。
    let verbosity = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "text": {"format": {"type": "text"}, "verbosity": "low"}
        }),
    )
    .unwrap();
    assert!(verbosity.extra.is_empty());
    let invalid_verbosity = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "text": {"verbosity": "extreme"}
        }),
    )
    .unwrap_err();
    assert!(matches!(
        &invalid_verbosity,
        ProtoError::UnsupportedCapability { field, .. } if field == "text.verbosity=extreme"
    ));
}

#[test]
fn openai_mid_conversation_system_messages_preserve_order() {
    let chat = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [
                {"role": "system", "content": "leading system"},
                {"role": "user", "content": "hello"},
                {"role": "system", "content": "mid system"},
                {"role": "assistant", "content": "hi"}
            ]
        }),
    )
    .unwrap();
    assert_eq!(chat.system.len(), 1);
    assert_eq!(chat.system[0].text, "leading system");
    assert_eq!(
        chat.messages
            .iter()
            .map(|message| message.role)
            .collect::<Vec<_>>(),
        vec![Role::User, Role::System, Role::Assistant]
    );

    let to_anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &chat, "claude", false).unwrap();
    assert_eq!(to_anthropic["system"], "leading system");
    assert_eq!(to_anthropic["messages"][0]["role"], "user");
    assert_eq!(to_anthropic["messages"][1]["role"], "system");
    assert_eq!(
        to_anthropic["messages"][1]["content"][0]["text"],
        "mid system"
    );
    assert_eq!(to_anthropic["messages"][2]["role"], "assistant");

    let to_responses = upstream::build_request(OPENAI_RESPONSES, &chat, "up", false).unwrap();
    assert_eq!(to_responses["instructions"], "leading system");
    assert_eq!(to_responses["input"][0]["role"], "user");
    assert_eq!(to_responses["input"][1]["role"], "developer");
    assert_eq!(to_responses["input"][1]["content"][0]["text"], "mid system");
    assert_eq!(to_responses["input"][2]["role"], "assistant");

    let responses = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "instructions": "leading system",
            "input": [
                {"type": "message", "role": "user", "content": [
                    {"type": "input_text", "text": "hello"}
                ]},
                {"type": "message", "role": "developer", "content": [
                    {"type": "input_text", "text": "mid developer"}
                ]}
            ]
        }),
    )
    .unwrap();
    assert_eq!(responses.system.len(), 1);
    assert_eq!(
        responses
            .messages
            .iter()
            .map(|message| message.role)
            .collect::<Vec<_>>(),
        vec![Role::User, Role::Developer]
    );
    let to_chat = upstream::build_request(OPENAI_CHAT, &responses, "up", false).unwrap();
    assert_eq!(to_chat["messages"][0]["role"], "system");
    assert_eq!(to_chat["messages"][0]["content"], "leading system");
    assert_eq!(to_chat["messages"][1]["role"], "user");
    assert_eq!(to_chat["messages"][2]["role"], "developer");
    assert_eq!(to_chat["messages"][2]["content"], "mid developer");

    let to_anthropic =
        upstream::build_request(ANTHROPIC_MESSAGES, &responses, "up", false).unwrap();
    assert_eq!(to_anthropic["system"], "leading system");
    assert_eq!(to_anthropic["messages"][0]["role"], "user");
    assert_eq!(to_anthropic["messages"][1]["role"], "system");
    assert_eq!(
        to_anthropic["messages"][1]["content"][0]["text"],
        "mid developer"
    );
}

#[test]
fn tool_and_service_fields_translate_across_protocols() {
    let schema = json!({"type": "object", "properties": {"city": {"type": "string"}}});
    let chat = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{
                "type": "function",
                "function": {"name": "f", "parameters": schema, "strict": true}
            }],
            "parallel_tool_calls": false,
            "service_tier": "default"
        }),
    )
    .unwrap();
    assert_eq!(chat.parallel_tool_calls, Some(false));
    assert_eq!(chat.service_tier, Some(ServiceTier::Standard));
    assert_eq!(chat.tools[0].strict, Some(true));

    let to_anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &chat, "claude", false).unwrap();
    assert_eq!(to_anthropic["tools"][0]["strict"], true);
    assert_eq!(
        to_anthropic["tool_choice"],
        json!({"type": "auto", "disable_parallel_tool_use": true})
    );
    assert_eq!(to_anthropic["service_tier"], "standard_only");

    let to_responses = upstream::build_request(OPENAI_RESPONSES, &chat, "up", false).unwrap();
    assert_eq!(to_responses["tools"][0]["strict"], true);
    assert_eq!(to_responses["parallel_tool_calls"], false);
    assert_eq!(to_responses["service_tier"], "default");

    let to_chat = upstream::build_request(OPENAI_CHAT, &chat, "up", false).unwrap();
    assert_eq!(to_chat["tools"][0]["function"]["strict"], true);
    assert_eq!(to_chat["parallel_tool_calls"], false);
    assert_eq!(to_chat["service_tier"], "default");

    let anthropic = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{"name": "f", "input_schema": schema, "strict": true}],
            "tool_choice": {"type": "any", "disable_parallel_tool_use": true},
            "top_k": 20,
            "service_tier": "auto"
        }),
    )
    .unwrap();
    assert_eq!(anthropic.top_k, Some(20));
    assert_eq!(anthropic.parallel_tool_calls, Some(false));
    for upstream_protocol in [OPENAI_CHAT, OPENAI_RESPONSES] {
        let built = upstream::build_request_with_report(upstream_protocol, &anthropic, "up", false)
            .unwrap();
        assert!(built.body.get("top_k").is_none(), "{upstream_protocol}");
        assert_eq!(
            built.dropped_fields,
            vec!["top_k".to_owned()],
            "{upstream_protocol}"
        );
    }
    assert_eq!(
        check_request(&anthropic, ANTHROPIC_MESSAGES, OPENAI_RESPONSES),
        Err(ProtoError::UnsupportedCapability {
            field: "top_k".to_owned(),
            protocol: OPENAI_RESPONSES.to_owned()
        })
    );
    let to_anthropic =
        upstream::build_request(ANTHROPIC_MESSAGES, &anthropic, "up", false).unwrap();
    assert_eq!(to_anthropic["top_k"], 20);
    assert_eq!(to_anthropic["service_tier"], "auto");
    assert_eq!(
        to_anthropic["tool_choice"],
        json!({"type": "any", "disable_parallel_tool_use": true})
    );

    let responses = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "tools": [{
                "type": "function",
                "name": "f",
                "parameters": schema,
                "strict": true
            }],
            "parallel_tool_calls": false,
            "service_tier": "flex"
        }),
    )
    .unwrap();
    assert_eq!(responses.service_tier, Some(ServiceTier::Flex));
    assert_eq!(responses.parallel_tool_calls, Some(false));
    assert_eq!(responses.tools[0].strict, Some(true));
    let built =
        upstream::build_request_with_report(ANTHROPIC_MESSAGES, &responses, "up", false).unwrap();
    assert!(built.body.get("service_tier").is_none());
    assert_eq!(built.dropped_fields, vec!["service_tier".to_owned()]);
}

#[test]
fn cache_markers_translate_between_anthropic_and_openai() {
    let anthropic_request = json!({
        "model": "gpt-6-2-sol",
        "system": [
            {
                "type": "text",
                "text": "stable legal prefix",
                "cache_control": {"type": "ephemeral", "ttl": "5m"}
            },
            {"type": "text", "text": "tail instructions"}
        ],
        "messages": [{
            "role": "user",
            "content": [{
                "type": "text",
                "text": "hello",
                "cache_control": {"type": "ephemeral", "ttl": "1h"}
            }]
        }],
        "tools": [{
            "name": "lookup",
            "description": "lookup",
            "input_schema": {"type": "object", "properties": {}},
            "cache_control": {"type": "ephemeral", "ttl": "5m"}
        }],
        "max_tokens": 1024
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &anthropic_request).unwrap();
    assert_eq!(ir.prompt_cache_options, Some(json!({"mode": "explicit"})));
    assert_eq!(ir.system.len(), 2);
    assert!(ir.system[0].cache_control.is_some());
    assert!(ir.tools[0].cache_control.is_some());

    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "gpt-6.2-sol", false).unwrap();
    assert!(responses.get("instructions").is_none());
    assert_eq!(
        responses["prompt_cache_options"],
        json!({"mode": "explicit"})
    );
    assert_eq!(responses["input"][0]["role"], "developer");
    assert_eq!(
        responses["input"][0]["content"][0]["text"],
        "stable legal prefix"
    );
    assert_eq!(
        responses["input"][0]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );
    assert_eq!(
        responses["input"][0]["content"][1]["text"],
        "tail instructions"
    );
    assert!(responses["input"][0]["content"][1]
        .get("prompt_cache_breakpoint")
        .is_none());
    assert_eq!(
        responses["input"][1]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "12h"})
    );
    assert_eq!(
        responses["tools"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );

    let chat = upstream::build_request(OPENAI_CHAT, &ir, "gpt-6.2-sol", false).unwrap();
    assert_eq!(chat["prompt_cache_options"], json!({"mode": "explicit"}));
    assert_eq!(
        chat["tools"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );
    assert_eq!(chat["messages"][0]["role"], "system");
    assert_eq!(
        chat["messages"][0]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );
    assert_eq!(
        chat["messages"][1]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "12h"})
    );

    let openai_request = json!({
        "model": "gpt-6-2-sol",
        "prompt_cache_options": {"mode": "explicit", "ttl": "30m"},
        "prompt_cache_key": "tenant-a",
        "input": [
            {
                "type": "message",
                "role": "developer",
                "content": [{
                    "type": "input_text",
                    "text": "stable prefix",
                    "prompt_cache_breakpoint": {"mode": "explicit", "ttl": "12h"}
                }]
            },
            {
                "type": "message",
                "role": "user",
                "content": [{
                    "type": "input_text",
                    "text": "hello",
                    "prompt_cache_breakpoint": {"mode": "explicit"}
                }]
            }
        ]
    });
    let ir = entry::parse_request(OPENAI_RESPONSES, &openai_request).unwrap();
    assert_eq!(ir.prompt_cache_key.as_deref(), Some("tenant-a"));
    assert_eq!(
        ir.prompt_cache_options,
        Some(json!({"mode": "explicit", "ttl": "30m"}))
    );

    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "claude", false).unwrap();
    assert_eq!(
        anthropic["system"][0]["cache_control"],
        json!({"type": "ephemeral", "ttl": "1h"})
    );
    assert_eq!(
        anthropic["messages"][0]["content"][0]["cache_control"],
        json!({"type": "ephemeral", "ttl": "5m"})
    );

    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "gpt-6.2-sol", false).unwrap();
    assert_eq!(
        responses["prompt_cache_options"],
        json!({"mode": "explicit", "ttl": "30m"})
    );
    assert_eq!(responses["prompt_cache_key"], "tenant-a");
    assert_eq!(responses["input"][0]["role"], "developer");
    assert_eq!(
        responses["input"][0]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "12h"})
    );
    assert_eq!(
        responses["input"][1]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );

    let chat_request = json!({
        "model": "gpt-6-2-sol",
        "prompt_cache_key": "tenant-chat",
        "prompt_cache_options": {"mode": "implicit"},
        "messages": [
            {
                "role": "system",
                "content": [{
                    "type": "text",
                    "text": "stable prefix",
                    "prompt_cache_breakpoint": {"mode": "explicit", "ttl": "30m"}
                }]
            },
            {
                "role": "user",
                "content": [{
                    "type": "text",
                    "text": "hello",
                    "prompt_cache_breakpoint": {"mode": "explicit"}
                }]
            }
        ]
    });
    let ir = entry::parse_request(OPENAI_CHAT, &chat_request).unwrap();
    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "gpt-6.2-sol", false).unwrap();
    assert_eq!(
        responses["prompt_cache_options"],
        json!({"mode": "implicit"})
    );
    assert_eq!(responses["prompt_cache_key"], "tenant-chat");
    assert_eq!(responses["input"][0]["role"], "developer");
    assert_eq!(
        responses["input"][0]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "30m"})
    );
    assert_eq!(
        responses["input"][1]["content"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit"})
    );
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

    let quota = ProtocolError::new(
        402,
        "quota_exhausted",
        "insufficient_quota",
        "Insufficient quota.",
    );
    let (status, body) = entry::render_error(ANTHROPIC_MESSAGES, &quota);
    assert_eq!(status, 402);
    assert_eq!(body["error"]["type"], "insufficient_quota");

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
        &json!({"model": "m", "messages": [{"role": "tool", "content": "x"}]}),
    )
    .unwrap_err();
    assert!(matches!(
        anthropic_role,
        ProtoError::UnsupportedCapability { ref field, .. } if field.contains("role=tool")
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
fn chat_upstream_uses_max_completion_tokens_for_new_openai_models() {
    let ir = ChatRequest {
        model: "alias".to_owned(),
        messages: vec![Message::text(Role::User, "hi")],
        max_tokens: Some(2048),
        ..ChatRequest::default()
    };
    for model in [
        "gpt-6.2-sol",
        "gpt-6-2-sol",
        "GPT-6-Test",
        "gpt-5.2",
        "o1",
        "o3-mini",
        "o4-mini",
    ] {
        let built = upstream::build_request(OPENAI_CHAT, &ir, model, false).unwrap();
        assert_eq!(built["max_completion_tokens"], 2048, "{model}");
        assert!(built.get("max_tokens").is_none(), "{model}");
    }
    for model in ["gpt-4o", "deepseek-v3", "qwen3-max", "up-stream-model"] {
        let built = upstream::build_request(OPENAI_CHAT, &ir, model, false).unwrap();
        assert_eq!(built["max_tokens"], 2048, "{model}");
        assert!(built.get("max_completion_tokens").is_none(), "{model}");
    }

    let from_anthropic = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "gpt-6-2-sol",
            "max_tokens": 128000,
            "messages": [{"role": "user", "content": "hi"}]
        }),
    )
    .unwrap();
    let chat = upstream::build_request(OPENAI_CHAT, &from_anthropic, "gpt-6.2-sol", false).unwrap();
    assert_eq!(chat["max_completion_tokens"], 128000);
    assert!(chat.get("max_tokens").is_none());

    let with_stop = ChatRequest {
        model: "alias".to_owned(),
        messages: vec![Message::text(Role::User, "hi")],
        max_tokens: Some(256),
        stop: vec!["END".to_owned()],
        ..ChatRequest::default()
    };
    for model in ["gpt-6.2-sol", "gpt-5.2", "o3-mini"] {
        let built = upstream::build_request(OPENAI_CHAT, &with_stop, model, false).unwrap();
        assert_eq!(built["max_completion_tokens"], 256, "{model}");
        assert!(built.get("max_tokens").is_none(), "{model}");
        assert!(built.get("stop").is_none(), "{model}");
    }
    for model in ["gpt-4o", "deepseek-v3"] {
        let built = upstream::build_request(OPENAI_CHAT, &with_stop, model, false).unwrap();
        assert_eq!(built["max_tokens"], 256, "{model}");
        assert_eq!(built["stop"], "END", "{model}");
    }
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
    assert_eq!(
        upstream::endpoint_suffix("gemini_generate_content"),
        Some("v1beta/models/{model}:generateContent")
    );
    assert_eq!(
        upstream::endpoint_path("gemini_generate_content", "gemini-2.5-pro", false).as_deref(),
        Some("v1beta/models/gemini-2.5-pro:generateContent")
    );
    assert_eq!(
        upstream::endpoint_path("gemini_generate_content", "models/gemini-2.5-pro", true)
            .as_deref(),
        Some("v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse")
    );
    assert_eq!(
        mf_proto::protocol_label(OPENAI_RESPONSES),
        "OpenAI Responses"
    );
    assert_eq!(
        mf_proto::protocol_label("gemini_generate_content"),
        "Gemini generateContent"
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

    // Anthropic 自适应思考（thinking.type=adaptive）作为启用思考且未指定预算处理，默认 high 档。
    let adaptive = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 16000,
            "messages": [{"role": "user", "content": "hi"}],
            "thinking": {"type": "adaptive"}
        }),
    )
    .unwrap();
    let adaptive_thinking = adaptive.thinking.as_ref().expect("adaptive thinking");
    assert!(adaptive_thinking.enabled);
    assert_eq!(adaptive_thinking.effort, None);
    assert_eq!(adaptive_thinking.budget_tokens, None);
    assert_eq!(
        adaptive_thinking.effective_effort().as_deref(),
        Some("high")
    );
    let chat = upstream::build_request(OPENAI_CHAT, &adaptive, "up", false).unwrap();
    assert_eq!(chat["reasoning_effort"], "high");
    let responses = upstream::build_request(OPENAI_RESPONSES, &adaptive, "up", false).unwrap();
    assert_eq!(responses["reasoning"], json!({"effort": "high"}));
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &adaptive, "up", false).unwrap();
    assert_eq!(
        anthropic["thinking"],
        json!({"type": "enabled", "budget_tokens": 4096})
    );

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
    assert_eq!(body["max_tokens"], 32_000);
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
        assert_eq!(anthropic["max_tokens"], json!(32_000), "{effort}");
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
        assert_eq!(ir.system.len(), 1);
        assert_eq!(ir.system[0].text, "You are helpful.");
        assert_eq!(ir.max_tokens, Some(2048));
        assert!(ir.stream);
        assert!(ir
            .messages
            .iter()
            .all(|message| !message.content.is_empty()));

        for upstream_protocol in PROTOCOLS {
            let report =
                upstream::build_request_with_report(upstream_protocol, &ir, "up-model", true)
                    .unwrap_or_else(|err| {
                        panic!("{entry_protocol} -> {upstream_protocol} build failed: {err}")
                    });
            let dropped_fields = report.dropped_fields;
            let built = report.body;
            if upstream_protocol == OPENAI_RESPONSES && !ir.stop.is_empty() {
                assert!(
                    dropped_fields.contains(&"stop".to_owned()),
                    "{entry_protocol} -> {upstream_protocol} must report dropped stop"
                );
            }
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
    assert_eq!(
        parsed.stream_options,
        Some(json!({"include_usage": false, "custom": "keep"}))
    );
    assert!(parsed.extra.is_empty());
    let built = upstream::build_request(OPENAI_CHAT, &parsed, "up", true).unwrap();
    assert_eq!(
        built["stream_options"],
        json!({"include_usage": true, "custom": "keep"})
    );
    for upstream_protocol in [OPENAI_RESPONSES, ANTHROPIC_MESSAGES] {
        let built = upstream::build_request(upstream_protocol, &parsed, "up", true).unwrap();
        assert_eq!(built["stream"], true);
        assert!(
            built.get("stream_options").is_none(),
            "{upstream_protocol} ignores chat-only stream_options"
        );
    }
    let invalid = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "stream_options": true
        }),
    )
    .unwrap_err();
    assert!(matches!(invalid, ProtoError::InvalidRequest(_)));
}

#[test]
fn responses_upstream_preserves_assistant_item_order_and_groups_parallel_calls() {
    let request = ChatRequest {
        model: "alias-model".to_owned(),
        messages: vec![
            Message::text(Role::User, "do both"),
            Message::new(
                Role::Assistant,
                vec![
                    ContentBlock::text("working"),
                    ContentBlock::tool_use("call_1", "alpha", json!({"x": 1})),
                    ContentBlock::tool_use("call_2", "beta", json!({})),
                ],
            ),
            Message::new(
                Role::Tool,
                vec![ContentBlock::tool_result("call_1", "one", false)],
            ),
            Message::new(
                Role::Tool,
                vec![ContentBlock::tool_result("call_2", "two", false)],
            ),
        ],
        ..ChatRequest::default()
    };
    let responses = upstream::build_request(OPENAI_RESPONSES, &request, "up", false).unwrap();
    let input = responses["input"].as_array().unwrap();
    assert_eq!(input.len(), 6);
    assert_eq!(input[0]["role"], "user");
    assert_eq!(input[1]["type"], "message");
    assert_eq!(input[1]["role"], "assistant");
    assert_eq!(input[1]["content"][0]["text"], "working");
    assert_eq!(input[2]["type"], "function_call");
    assert_eq!(input[2]["call_id"], "call_1");
    assert_eq!(input[3]["type"], "function_call");
    assert_eq!(input[3]["call_id"], "call_2");
    assert_eq!(input[4]["type"], "function_call_output");
    assert_eq!(input[4]["call_id"], "call_1");
    assert_eq!(input[5]["type"], "function_call_output");
    assert_eq!(input[5]["call_id"], "call_2");

    let chat = upstream::build_request(OPENAI_CHAT, &request, "up", false).unwrap();
    let messages = chat["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"], "working");
    assert_eq!(messages[1]["tool_calls"].as_array().unwrap().len(), 2);

    let body = json!({
        "model": "alias-model",
        "input": [
            {"role": "user", "content": "do both"},
            {"type": "reasoning", "summary": [{"type": "summary_text", "text": "think"}]},
            {"type": "function_call", "call_id": "call_1", "name": "alpha", "arguments": "{\"x\":1}"},
            {"type": "function_call", "call_id": "call_2", "name": "beta", "arguments": "{}"},
            {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "done"}]},
            {"type": "function_call_output", "call_id": "call_1", "output": "one"},
            {"type": "function_call_output", "call_id": "call_2", "output": "two"}
        ]
    });
    let ir = entry::parse_request(OPENAI_RESPONSES, &body).unwrap();
    let roles: Vec<Role> = ir.messages.iter().map(|message| message.role).collect();
    assert_eq!(
        roles,
        vec![Role::User, Role::Assistant, Role::Tool, Role::Tool]
    );
    assert_eq!(ir.messages[1].content.len(), 4);
    let chat = upstream::build_request(OPENAI_CHAT, &ir, "up", false).unwrap();
    let messages = chat["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["reasoning_content"], "think");
    assert_eq!(messages[1]["content"], "done");
    assert_eq!(messages[1]["tool_calls"].as_array().unwrap().len(), 2);
}

#[test]
fn responses_upstream_decoder_recovers_done_items_and_incomplete_reasons() {
    let mut decoder = upstream::build_decoder(OPENAI_RESPONSES).unwrap();
    let chunks = [
        json!({"type":"response.created","response":{"id":"resp_1","object":"response","status":"in_progress","model":"m","output":[]}}),
        json!({"type":"response.output_item.done","output_index":0,"item":{"id":"msg_1","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"hello"}]}}),
        json!({"type":"response.output_item.added","output_index":1,"item":{"id":"fc_1","type":"function_call","call_id":"call_1","name":"alpha","arguments":""}}),
        json!({"type":"response.output_item.done","output_index":1,"item":{"id":"fc_1","type":"function_call","call_id":"call_1","name":"alpha","arguments":"{\"x\":1}"}}),
        json!({"type":"response.output_item.done","output_index":2,"item":{"id":"fc_2","type":"function_call","call_id":"call_2","name":"beta","arguments":"{\"y\":2}"}}),
        json!({"type":"response.completed","response":{"id":"resp_1","status":"completed","model":"m","output":[],"usage":{"input_tokens":3,"output_tokens":4}}}),
    ];
    let mut events = Vec::new();
    for chunk in chunks {
        events.extend(decoder.decode(&chunk.to_string()));
    }
    events.extend(decoder.finish());

    let mut text = String::new();
    let mut calls: Vec<(usize, String, String, String)> = Vec::new();
    for event in &events {
        match event {
            StreamEvent::ContentDelta { text: delta } => text.push_str(delta),
            StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
                ..
            } => {
                if let Some(existing) = calls.iter_mut().find(|call| call.0 == *index) {
                    if let Some(id) = id {
                        existing.1 = id.clone();
                    }
                    if let Some(name) = name {
                        existing.2 = name.clone();
                    }
                    existing.3.push_str(arguments_delta);
                } else {
                    calls.push((
                        *index,
                        id.clone().unwrap_or_default(),
                        name.clone().unwrap_or_default(),
                        arguments_delta.clone(),
                    ));
                }
            }
            _ => {}
        }
    }
    assert_eq!(text, "hello");
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0],
        (
            0,
            "call_1".to_owned(),
            "alpha".to_owned(),
            "{\"x\":1}".to_owned()
        )
    );
    assert_eq!(
        calls[1],
        (
            1,
            "call_2".to_owned(),
            "beta".to_owned(),
            "{\"y\":2}".to_owned()
        )
    );

    let mut decoder = upstream::build_decoder(OPENAI_RESPONSES).unwrap();
    let events = decoder.decode(
        &json!({
            "type": "response.completed",
            "response": {
                "id": "resp_2",
                "status": "completed",
                "model": "m",
                "output": [
                    {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "ok"}]},
                    {"type": "function_call", "call_id": "call_a", "name": "a", "arguments": "{}"},
                    {"type": "function_call", "call_id": "call_b", "name": "b", "arguments": "{}"}
                ]
            }
        })
        .to_string(),
    );
    let indices: Vec<usize> = events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::ToolCallDelta { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(indices, vec![0, 1]);

    let mut decoder = upstream::build_decoder(OPENAI_RESPONSES).unwrap();
    let events = decoder.decode(
        &json!({
            "type": "response.incomplete",
            "response": {
                "id": "resp_3",
                "status": "incomplete",
                "model": "m",
                "incomplete_details": {"reason": "content_filter"},
                "output": []
            }
        })
        .to_string(),
    );
    let finish = events.iter().find_map(|event| match event {
        StreamEvent::MessageStop { finish_reason } => Some(finish_reason.clone()),
        _ => None,
    });
    assert_eq!(finish, Some(Some(FinishReason::ContentFilter)));
}

#[test]
fn responses_entry_encoder_marks_length_and_filter_as_incomplete() {
    for (reason, expected) in [
        (FinishReason::Length, "max_output_tokens"),
        (FinishReason::ContentFilter, "content_filter"),
    ] {
        let response = ChatResponse {
            id: "resp_1".to_owned(),
            model: "up".to_owned(),
            content: vec![ContentBlock::text("partial")],
            finish_reason: reason.clone(),
            usage_raw: json!({"input_tokens": 1, "output_tokens": 2}),
        };
        let rendered = entry::render_response(OPENAI_RESPONSES, &response).unwrap();
        assert_eq!(rendered["status"], "incomplete");
        assert_eq!(rendered["incomplete_details"]["reason"], expected);
        assert_eq!(rendered["output"][0]["status"], "incomplete");

        let mut encoder = entry::build_encoder(OPENAI_RESPONSES, "alias").unwrap();
        let mut raw = String::new();
        raw.push_str(&encoder.encode(&StreamEvent::MessageStart {
            id: "resp_1".to_owned(),
            model: "up".to_owned(),
        }));
        raw.push_str(&encoder.encode(&StreamEvent::ContentDelta {
            text: "partial".to_owned(),
        }));
        raw.push_str(&encoder.encode(&StreamEvent::MessageStop {
            finish_reason: Some(reason),
        }));
        raw.push_str(&encoder.finish());
        let frames = parse_frames(&raw);
        assert!(frames
            .iter()
            .any(|(event, _)| event.as_deref() == Some("response.created")));
        assert!(frames
            .iter()
            .any(|(event, _)| event.as_deref() == Some("response.in_progress")));
        let (event, data) = frames
            .iter()
            .find(|(event, _)| {
                matches!(
                    event.as_deref(),
                    Some("response.completed" | "response.incomplete")
                )
            })
            .expect("terminal event");
        assert_eq!(event.as_deref(), Some("response.incomplete"));
        assert_eq!(data["response"]["status"], "incomplete");
        assert_eq!(data["response"]["incomplete_details"]["reason"], expected);
        let done = frames
            .iter()
            .find(|(event, data)| {
                event.as_deref() == Some("response.output_item.done")
                    && data["item"]["type"] == "message"
            })
            .expect("message item done");
        assert_eq!(done.1["item"]["status"], "incomplete");
    }
}

#[test]
fn unsupported_tool_and_legacy_shapes_fail_closed() {
    let err = entry::parse_request(
        OPENAI_CHAT,
        &json!({"model":"m","messages":[{"role":"function","name":"f","content":"ok"}]}),
    )
    .unwrap_err();
    assert!(
        matches!(err, ProtoError::UnsupportedCapability { ref field, .. } if field == "messages[].role=function")
    );

    let err = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{
                "role": "assistant",
                "content": null,
                "function_call": {"name": "f", "arguments": "{}"}
            }]
        }),
    )
    .unwrap_err();
    assert!(
        matches!(err, ProtoError::UnsupportedCapability { ref field, .. } if field == "messages[].function_call")
    );

    let err = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{
                "role": "tool",
                "tool_call_id": "c1",
                "content": [
                    {"type": "text", "text": "see"},
                    {"type": "input_audio", "input_audio": {"data": "AA==", "format": "wav"}}
                ]
            }]
        }),
    )
    .unwrap_err();
    assert!(
        matches!(err, ProtoError::UnsupportedCapability { ref field, .. } if field == "messages[].content[].type=input_audio")
    );

    let err = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": [{
                "type": "function_call_output",
                "call_id": "c1",
                "output": [
                    {"type": "input_text", "text": "see"},
                    {"type": "input_file", "file_id": "file-123"}
                ]
            }]
        }),
    )
    .unwrap_err();
    assert!(
        matches!(err, ProtoError::UnsupportedCapability { ref field, .. } if field == "input[].output[].file_id")
    );

    let err = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{"type": "web_search_20250305", "name": "web_search"}]
        }),
    )
    .unwrap_err();
    assert!(
        matches!(err, ProtoError::UnsupportedCapability { ref field, .. } if field == "tools[].type=web_search_20250305")
    );
    let custom = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{
                "type": "custom",
                "name": "lookup",
                "input_schema": {"type": "object", "properties": {}}
            }]
        }),
    )
    .unwrap();
    assert_eq!(custom.tools[0].name, "lookup");
}

#[test]
fn tool_media_relays_across_protocols_and_history_is_repaired() {
    let anthropic_body = json!({
        "model": "m",
        "max_tokens": 2048,
        "messages": [
            {"role": "user", "content": "run"},
            {"role": "assistant", "content": [{
                "type": "tool_use", "id": "call_1", "name": "inspect", "input": {}
            }]},
            {"role": "user", "content": [{
                "type": "tool_result",
                "tool_use_id": "call_1",
                "content": [
                    {"type": "text", "text": "see attached"},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AAAA"}},
                    {"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": "BBBB"}, "title": "report.pdf"}
                ]
            }]}
        ]
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &anthropic_body).unwrap();
    let tool_result = &ir.messages[2].content[0];
    assert!(
        matches!(tool_result, ContentBlock::ToolResult { content, media, .. } if content == "see attached" && media.len() == 2)
    );

    let chat = upstream::build_request(OPENAI_CHAT, &ir, "up", false).unwrap();
    let messages = chat["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[2]["role"], "tool");
    assert_eq!(messages[2]["tool_call_id"], "call_1");
    assert_eq!(messages[2]["content"], "see attached");
    assert_eq!(messages[3]["role"], "user");
    assert_eq!(
        messages[3]["content"][0]["text"],
        "Media returned by the preceding tool call(s):"
    );
    assert_eq!(
        messages[3]["content"][1]["image_url"]["url"],
        "data:image/png;base64,AAAA"
    );
    assert_eq!(messages[3]["content"][2]["type"], "file");
    assert_eq!(
        messages[3]["content"][2]["file"]["file_data"],
        "data:application/pdf;base64,BBBB"
    );

    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "up", false).unwrap();
    let output = responses["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "function_call_output")
        .expect("function_call_output");
    assert_eq!(output["call_id"], "call_1");
    assert_eq!(
        output["output"][0],
        json!({"type": "input_text", "text": "see attached"})
    );
    assert_eq!(
        output["output"][1],
        json!({"type": "input_image", "image_url": "data:image/png;base64,AAAA"})
    );
    assert_eq!(output["output"][2]["type"], "input_file");
    assert_eq!(output["output"][2]["filename"], "report.pdf");
    assert_eq!(
        output["output"][2]["file_data"],
        "data:application/pdf;base64,BBBB"
    );

    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", false).unwrap();
    let tool_message = anthropic["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| {
            message["content"]
                .as_array()
                .is_some_and(|blocks| blocks.iter().any(|block| block["type"] == "tool_result"))
        })
        .expect("anthropic tool_result");
    let result = &tool_message["content"][0];
    assert_eq!(result["type"], "tool_result");
    assert_eq!(
        result["content"][0],
        json!({"type": "text", "text": "see attached"})
    );
    assert_eq!(
        result["content"][1]["source"],
        json!({"type": "base64", "media_type": "image/png", "data": "AAAA"})
    );
    assert_eq!(
        result["content"][2]["source"],
        json!({"type": "base64", "media_type": "application/pdf", "data": "BBBB"})
    );
    assert_eq!(result["content"][2]["title"], "report.pdf");

    // 仅图片的 tool_result 在 Chat 上游确保 tool message 非空，并中继到后续 user 消息。
    let image_only = entry::parse_request(
        ANTHROPIC_MESSAGES,
        &json!({
            "model": "m",
            "max_tokens": 512,
            "messages": [
                {"role": "user", "content": "go"},
                {"role": "assistant", "content": [{"type": "tool_use", "id": "call_9", "name": "img", "input": {}}]},
                {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "call_9", "content": [
                    {"type": "image", "source": {"type": "url", "url": "https://example.com/a.png"}}
                ]}]}
            ]
        }),
    )
    .unwrap();
    let chat = upstream::build_request(OPENAI_CHAT, &image_only, "up", false).unwrap();
    let messages = chat["messages"].as_array().unwrap();
    assert!(messages[2]["content"]
        .as_str()
        .unwrap()
        .contains("Tool returned image content"));
    assert_eq!(messages[3]["role"], "user");
    assert_eq!(
        messages[3]["content"][1]["image_url"]["url"],
        "https://example.com/a.png"
    );

    // Responses 入口 function_call_output 的 input_image/input_file 保留并转 Anthropic。
    let responses_media = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": [
                {"role": "user", "content": "go"},
                {"type": "function_call", "call_id": "c1", "name": "f", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": [
                    {"type": "input_text", "text": "result"},
                    {"type": "input_image", "image_url": "data:image/png;base64,AAAA"},
                    {"type": "input_file", "filename": "a.pdf", "file_data": "data:application/pdf;base64,BBBB"}
                ]}
            ]
        }),
    )
    .unwrap();
    let anthropic =
        upstream::build_request(ANTHROPIC_MESSAGES, &responses_media, "up", false).unwrap();
    let last = anthropic["messages"]
        .as_array()
        .unwrap()
        .last()
        .expect("last message");
    assert_eq!(last["content"][0]["type"], "tool_result");
    assert_eq!(last["content"][0]["content"][0]["text"], "result");
    assert_eq!(last["content"][0]["content"][1]["type"], "image");
    assert_eq!(last["content"][0]["content"][2]["type"], "document");

    // 历史修复：孤儿 tool_result 降级为 text；缺失 tool_result 的 tool_use 自动补齐。
    let broken = ChatRequest {
        model: "m".to_owned(),
        messages: vec![
            Message::new(
                Role::Tool,
                vec![ContentBlock::tool_result("orphan", "lost", false)],
            ),
            Message::new(Role::User, vec![ContentBlock::text("continue")]),
            Message::new(
                Role::Assistant,
                vec![ContentBlock::tool_use("call_2", "f", json!({}))],
            ),
            Message::new(Role::User, vec![ContentBlock::text("next")]),
        ],
        ..ChatRequest::default()
    };
    let repaired = upstream::build_request(ANTHROPIC_MESSAGES, &broken, "up", false).unwrap();
    let messages = repaired["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "user");
    let first_blocks = messages[0]["content"].as_array().unwrap();
    assert!(first_blocks
        .iter()
        .all(|block| block["type"] != "tool_result"));
    assert!(first_blocks
        .iter()
        .any(|block| block["text"] == "lost" || block["text"] == "lost\n"));
    let last = messages.last().unwrap();
    assert_eq!(last["content"][0]["type"], "tool_result");
    assert_eq!(last["content"][0]["tool_use_id"], "call_2");
    assert_eq!(last["content"][0]["is_error"], true);
    assert_eq!(last["content"][1]["type"], "text");
    assert_eq!(last["content"][1]["text"], "next");

    // Anthropic 要求消息非空且首条为 user：仅 system 或 assistant-first 时补 user 占位。
    let system_only = ChatRequest {
        model: "m".to_owned(),
        system: vec![SystemBlock::new("sys")],
        ..ChatRequest::default()
    };
    let built = upstream::build_request(ANTHROPIC_MESSAGES, &system_only, "up", false).unwrap();
    assert_eq!(built["max_tokens"], 32_000);
    assert_eq!(built["messages"].as_array().unwrap().len(), 1);
    assert_eq!(built["messages"][0]["role"], "user");
    let assistant_first = ChatRequest {
        model: "m".to_owned(),
        messages: vec![Message::text(Role::Assistant, "prefill")],
        ..ChatRequest::default()
    };
    let built = upstream::build_request(ANTHROPIC_MESSAGES, &assistant_first, "up", false).unwrap();
    let messages = built["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[1]["role"], "assistant");
}

#[test]
fn thinking_signatures_and_redacted_blocks_round_trip_and_stream() {
    let anthropic_body = json!({
        "model": "m",
        "max_tokens": 2048,
        "messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": [
                {"type": "thinking", "thinking": "plan", "signature": "sig-1"},
                {"type": "redacted_thinking", "data": "opaque-1"},
                {"type": "text", "text": "hello"}
            ]},
            {"role": "user", "content": "next"}
        ]
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &anthropic_body).unwrap();
    assert!(matches!(
        &ir.messages[1].content[0],
        ContentBlock::Thinking { thinking, signature } if thinking == "plan" && signature.as_deref() == Some("sig-1")
    ));
    assert!(matches!(
        &ir.messages[1].content[1],
        ContentBlock::RedactedThinking { data } if data == "opaque-1"
    ));

    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "up", false).unwrap();
    let input = responses["input"].as_array().unwrap();
    assert_eq!(input[1]["type"], "reasoning");
    assert_eq!(
        input[1]["encrypted_content"],
        "claude-thinking-signature:sig-1"
    );
    assert_eq!(input[1]["summary"][0]["text"], "plan");
    assert_eq!(input[2]["type"], "reasoning");
    assert_eq!(
        input[2]["encrypted_content"],
        "claude-redacted-thinking:opaque-1"
    );
    assert_eq!(input[2]["summary"], json!([]));
    assert_eq!(input[3]["type"], "message");
    assert_eq!(input[3]["role"], "assistant");
    assert_eq!(input[3]["content"][0]["text"], "hello");

    let roundtrip = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": [input[1].clone(), input[2].clone(), input[3].clone()]
        }),
    )
    .unwrap();
    assert_eq!(roundtrip.messages.len(), 1);
    assert!(matches!(
        &roundtrip.messages[0].content[0],
        ContentBlock::Thinking { thinking, signature } if thinking == "plan" && signature.as_deref() == Some("sig-1")
    ));
    assert!(matches!(
        &roundtrip.messages[0].content[1],
        ContentBlock::RedactedThinking { data } if data == "opaque-1"
    ));

    let response = ChatResponse {
        id: "resp_1".to_owned(),
        model: "up".to_owned(),
        content: vec![
            ContentBlock::Thinking {
                thinking: "plan".to_owned(),
                signature: Some("sig-1".to_owned()),
            },
            ContentBlock::RedactedThinking {
                data: "opaque-1".to_owned(),
            },
            ContentBlock::text("answer"),
        ],
        finish_reason: FinishReason::Stop,
        usage_raw: json!({}),
    };
    let rendered = entry::render_response(OPENAI_RESPONSES, &response).unwrap();
    assert_eq!(
        rendered["output"][0]["encrypted_content"],
        "claude-thinking-signature:sig-1"
    );
    assert_eq!(
        rendered["output"][1]["encrypted_content"],
        "claude-redacted-thinking:opaque-1"
    );
    assert_eq!(rendered["output"][2]["type"], "message");
    let anthropic = entry::render_response(ANTHROPIC_MESSAGES, &response).unwrap();
    assert_eq!(anthropic["content"][0]["signature"], "sig-1");
    assert_eq!(anthropic["content"][1]["type"], "redacted_thinking");
    assert_eq!(anthropic["content"][1]["data"], "opaque-1");

    let parsed_upstream = upstream::parse_response(
        ANTHROPIC_MESSAGES,
        &json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "model": "up",
            "content": [
                {"type": "thinking", "thinking": "plan", "signature": "sig-1"},
                {"type": "redacted_thinking", "data": "opaque-1"}
            ],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 1, "output_tokens": 1}
        }),
    )
    .unwrap();
    assert!(matches!(
        &parsed_upstream.content[0],
        ContentBlock::Thinking { signature, .. } if signature.as_deref() == Some("sig-1")
    ));
    assert!(matches!(
        &parsed_upstream.content[1],
        ContentBlock::RedactedThinking { data } if data == "opaque-1"
    ));

    let mut decoder = upstream::build_decoder(ANTHROPIC_MESSAGES).unwrap();
    let chunks = [
        json!({"type":"message_start","message":{"id":"msg_s","type":"message","role":"assistant","model":"up","content":[],"usage":{"input_tokens":3,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"plan"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig-chunk1"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig-chunk2"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"redacted_thinking","data":"opaque-stream"}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":5}}),
        json!({"type":"message_stop"}),
    ];
    let mut ir_events = Vec::new();
    for chunk in chunks {
        ir_events.extend(decoder.decode(&chunk.to_string()));
    }
    ir_events.extend(decoder.finish());
    assert!(ir_events.iter().any(
        |event| matches!(event, StreamEvent::ThinkingSignatureDelta { signature } if signature == "sig-chunk1")
    ));
    assert!(ir_events.iter().any(
        |event| matches!(event, StreamEvent::RedactedThinking { data } if data == "opaque-stream")
    ));

    let mut responses_encoder = entry::build_encoder(OPENAI_RESPONSES, "alias").unwrap();
    let mut responses_raw = String::new();
    for event in &ir_events {
        responses_raw.push_str(&responses_encoder.encode(event));
    }
    responses_raw.push_str(&responses_encoder.finish());
    let responses_frames = parse_frames(&responses_raw);
    let reasoning_done: Vec<&Value> = responses_frames
        .iter()
        .filter(|(event, data)| {
            event.as_deref() == Some("response.output_item.done")
                && data["item"]["type"] == "reasoning"
        })
        .map(|(_, data)| data)
        .collect();
    assert_eq!(reasoning_done.len(), 2);
    assert_eq!(
        reasoning_done[0]["item"]["encrypted_content"],
        "claude-thinking-signature:sig-chunk1sig-chunk2"
    );
    assert_eq!(
        reasoning_done[1]["item"]["encrypted_content"],
        "claude-redacted-thinking:opaque-stream"
    );

    let mut anthropic_encoder = entry::build_encoder(ANTHROPIC_MESSAGES, "alias").unwrap();
    let mut anthropic_raw = String::new();
    for event in &ir_events {
        anthropic_raw.push_str(&anthropic_encoder.encode(event));
    }
    anthropic_raw.push_str(&anthropic_encoder.finish());
    let anthropic_frames = parse_frames(&anthropic_raw);
    assert!(anthropic_frames.iter().any(|(event, data)| {
        event.as_deref() == Some("content_block_delta")
            && data["delta"]["type"] == "signature_delta"
            && data["delta"]["signature"] == "sig-chunk1"
    }));
    assert!(anthropic_frames.iter().any(|(event, data)| {
        event.as_deref() == Some("content_block_start")
            && data["content_block"]["type"] == "redacted_thinking"
            && data["content_block"]["data"] == "opaque-stream"
    }));

    let mut upstream_decoder = upstream::build_decoder(OPENAI_RESPONSES).unwrap();
    let events = upstream_decoder.decode(
        &json!({
            "type": "response.output_item.done",
            "output_index": 0,
            "item": {
                "id": "rs_1",
                "type": "reasoning",
                "status": "completed",
                "summary": [{"type": "summary_text", "text": "plan"}],
                "encrypted_content": "claude-thinking-signature:sig-upstream"
            }
        })
        .to_string(),
    );
    assert!(events.iter().any(
        |event| matches!(event, StreamEvent::ThinkingDelta { thinking } if thinking == "plan")
    ));
    assert!(events.iter().any(
        |event| matches!(event, StreamEvent::ThinkingSignatureDelta { signature } if signature == "sig-upstream")
    ));
}

#[test]
fn responses_stream_error_finalizes_partial_items_and_emits_failed() {
    let mut encoder = entry::build_encoder(OPENAI_RESPONSES, "alias").unwrap();
    let mut raw = String::new();
    raw.push_str(&encoder.encode(&StreamEvent::MessageStart {
        id: "resp_1".to_owned(),
        model: "up".to_owned(),
    }));
    raw.push_str(&encoder.encode(&StreamEvent::ContentDelta {
        text: "partial".to_owned(),
    }));
    let error = ProtocolError::new(500, "upstream_error", "api_error", "boom");
    raw.push_str(&encoder.encode(&StreamEvent::Error(error)));
    raw.push_str(&encoder.finish());
    let frames = parse_frames(&raw);
    assert!(frames
        .iter()
        .any(|(event, _)| event.as_deref() == Some("error")));
    let (_, failed) = frames
        .iter()
        .find(|(event, _)| event.as_deref() == Some("response.failed"))
        .expect("response.failed");
    assert_eq!(failed["response"]["status"], "failed");
    assert_eq!(failed["response"]["error"]["message"], "boom");
    assert_eq!(failed["response"]["output"][0]["status"], "incomplete");
    assert_eq!(
        failed["response"]["output"][0]["content"][0]["text"],
        "partial"
    );
    assert!(frames.iter().any(|(event, data)| {
        event.as_deref() == Some("response.output_item.done")
            && data["item"]["status"] == "incomplete"
    }));
}

#[test]
fn responses_compat_hints_are_accepted_for_canonical_translation() {
    let body = json!({
        "model": "m",
        "input": "hi",
        "store": false,
        "include": ["reasoning.encrypted_content"],
        "reasoning": {"effort": "high", "summary": "auto"},
        "prompt_cache_key": "cache-1",
        "stream": true,
        "text": {"verbosity": "medium"}
    });
    let ir = entry::parse_request(OPENAI_RESPONSES, &body).unwrap();
    assert!(ir.extra.is_empty());
    assert_eq!(ir.prompt_cache_key.as_deref(), Some("cache-1"));
    let chat = upstream::build_request(OPENAI_CHAT, &ir, "up", true).unwrap();
    assert_eq!(chat["stream"], true);
    assert_eq!(chat["stream_options"]["include_usage"], true);
    assert_eq!(chat["store"], json!(false));
    let responses = upstream::build_request(OPENAI_RESPONSES, &ir, "up", true).unwrap();
    assert_eq!(responses["store"], json!(false));
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", true).unwrap();
    assert_eq!(anthropic["stream"], true);
    assert_eq!(anthropic["max_tokens"], 32_000);
    assert!(anthropic.get("store").is_none());

    for (field, value) in [("store", json!("yes")), ("include", json!("reasoning"))] {
        let mut invalid = body.clone();
        invalid[field] = value;
        let err = entry::parse_request(OPENAI_RESPONSES, &invalid).unwrap_err();
        assert!(matches!(err, ProtoError::InvalidRequest(_)), "{field}");
    }

    let with_extra = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({"model": "m", "input": "hi", "truncation": "auto"}),
    )
    .unwrap();
    assert!(with_extra.extra.contains_key("truncation"));
    let built = upstream::build_request_with_report(OPENAI_CHAT, &with_extra, "up", false).unwrap();
    assert!(built.body.get("truncation").is_none());
    assert_eq!(built.dropped_fields, vec!["truncation".to_owned()]);

    // Chat 工具定义缓存断点与 Anthropic/Responses 互转。
    let chat_tool = entry::parse_request(
        OPENAI_CHAT,
        &json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{
                "type": "function",
                "function": {"name": "f", "parameters": {"type": "object", "properties": {}}},
                "prompt_cache_breakpoint": {"mode": "explicit", "ttl": "12h"}
            }]
        }),
    )
    .unwrap();
    assert!(chat_tool.tools[0].cache_control.is_some());
    let responses = upstream::build_request(OPENAI_RESPONSES, &chat_tool, "up", false).unwrap();
    assert_eq!(
        responses["tools"][0]["prompt_cache_breakpoint"],
        json!({"mode": "explicit", "ttl": "12h"})
    );
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &chat_tool, "up", false).unwrap();
    assert_eq!(
        anthropic["tools"][0]["cache_control"],
        json!({"type": "ephemeral", "ttl": "1h"})
    );
}

#[test]
fn responses_namespace_and_custom_tools_project_and_restore() {
    let body = json!({
        "model": "gpt-6-2-sol",
        "input": [
            {"role": "user", "content": "hello"},
            {
                "type": "additional_tools",
                "id": "at_1",
                "role": "developer",
                "tools": [
                    {
                        "type": "namespace",
                        "name": "functions",
                        "description": "",
                        "tools": [
                            {
                                "type": "custom",
                                "name": "exec",
                                "description": "Run JS code",
                                "format": {"type": "grammar", "syntax": "lark", "definition": "start: SOURCE"}
                            },
                            {
                                "type": "function",
                                "name": "wait",
                                "description": "Wait",
                                "strict": false,
                                "parameters": {
                                    "type": "object",
                                    "properties": {"ms": {"type": "number"}},
                                    "required": ["ms"]
                                }
                            }
                        ]
                    },
                    {
                        "type": "namespace",
                        "name": "clock",
                        "description": "Tools for reading time.",
                        "tools": [{
                            "type": "function",
                            "name": "sleep",
                            "description": "Pause",
                            "strict": false,
                            "parameters": {
                                "type": "object",
                                "properties": {"duration_ms": {"type": "number"}}
                            }
                        }]
                    }
                ]
            },
            {
                "type": "function_call",
                "call_id": "call_wait",
                "namespace": "functions",
                "name": "wait",
                "arguments": "{\"ms\":10}"
            },
            {"type": "function_call_output", "call_id": "call_wait", "output": "ok"},
            {
                "type": "custom_tool_call",
                "call_id": "call_exec",
                "namespace": "functions",
                "name": "exec",
                "input": "console.log(1);"
            },
            {"type": "custom_tool_call_output", "call_id": "call_exec", "output": "done"}
        ],
        "tools": [
            {
                "type": "namespace",
                "name": "clock",
                "description": "Tools for reading time.",
                "tools": [{
                    "type": "function",
                    "name": "sleep",
                    "description": "Pause",
                    "strict": false,
                    "parameters": {
                        "type": "object",
                        "properties": {"duration_ms": {"type": "number"}}
                    }
                }]
            },
            {
                "type": "namespace",
                "name": "mcp__node_repl",
                "description": "Node REPL",
                "tools": [{
                    "type": "function",
                    "name": "js",
                    "description": "Run JS",
                    "parameters": {"type": "object", "properties": {}}
                }]
            }
        ],
        "tool_choice": {"type": "function", "name": "sleep", "namespace": "clock"}
    });
    let ir = entry::parse_request(OPENAI_RESPONSES, &body).unwrap();
    assert!(ir.unsupported_tools.is_empty());
    let names: Vec<&str> = ir.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "clock__sleep",
            "mcp__node_repl__js",
            "functions__exec",
            "functions__wait"
        ]
    );
    let exec = ir
        .tools
        .iter()
        .find(|tool| tool.name == "functions__exec")
        .unwrap();
    assert_eq!(exec.kind, ToolKind::Custom);
    assert_eq!(exec.original_name.as_deref(), Some("exec"));
    assert_eq!(exec.namespace.as_deref(), Some("functions"));
    assert_eq!(exec.parameters["required"], json!(["input"]));
    assert_eq!(exec.description.as_deref(), Some("Run JS code"));
    let sleep = ir
        .tools
        .iter()
        .find(|tool| tool.name == "clock__sleep")
        .unwrap();
    assert_eq!(sleep.kind, ToolKind::Function);
    assert_eq!(sleep.original_name.as_deref(), Some("sleep"));
    assert_eq!(sleep.namespace.as_deref(), Some("clock"));
    assert_eq!(
        sleep.description.as_deref(),
        Some("Tools for reading time.\n\nPause")
    );
    assert_eq!(
        ir.tool_choice,
        Some(ToolChoice::Tool {
            name: "clock__sleep".to_owned()
        })
    );

    let roles: Vec<Role> = ir.messages.iter().map(|message| message.role).collect();
    assert_eq!(
        roles,
        vec![
            Role::User,
            Role::Assistant,
            Role::Tool,
            Role::Assistant,
            Role::Tool
        ]
    );
    assert!(matches!(
        &ir.messages[1].content[0],
        ContentBlock::ToolUse { id, name, .. }
            if id == "call_wait" && name == "functions__wait"
    ));
    assert!(matches!(
        &ir.messages[3].content[0],
        ContentBlock::ToolUse {
            id, name, input, ..
        } if id == "call_exec"
                && name == "functions__exec"
                && input["input"] == "console.log(1);"
    ));

    let chat = upstream::build_request(OPENAI_CHAT, &ir, "up", false).unwrap();
    let chat_tools = chat["tools"].as_array().unwrap();
    let exec_tool = chat_tools
        .iter()
        .find(|tool| tool["function"]["name"] == "functions__exec")
        .expect("projected custom tool");
    assert_eq!(
        exec_tool["function"]["parameters"]["required"],
        json!(["input"])
    );
    assert_eq!(
        chat["tool_choice"],
        json!({"type": "function", "function": {"name": "clock__sleep"}})
    );
    assert!(chat["messages"].as_array().unwrap().iter().any(|message| {
        message["role"] == "assistant"
            && message["tool_calls"].as_array().is_some_and(|calls| {
                calls
                    .iter()
                    .any(|call| call["function"]["name"] == "functions__wait")
            })
    }));
    let anthropic = upstream::build_request(ANTHROPIC_MESSAGES, &ir, "up", false).unwrap();
    assert!(anthropic["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tool| tool["name"] == "functions__exec"));
    assert_eq!(
        anthropic["tool_choice"],
        json!({"type": "tool", "name": "clock__sleep"})
    );

    let response = ChatResponse {
        id: "resp_1".to_owned(),
        model: "up".to_owned(),
        content: vec![
            ContentBlock::tool_use("call_wait", "functions__wait", json!({"ms": 10})),
            ContentBlock::tool_use(
                "call_exec",
                "functions__exec",
                json!({"input": "console.log(1);"}),
            ),
            ContentBlock::tool_use("call_js", "mcp__node_repl__js", json!({})),
        ],
        finish_reason: FinishReason::ToolCalls,
        usage_raw: json!({}),
    };
    let rendered =
        entry::render_response_with_tools(OPENAI_RESPONSES, &response, &ir.tools).unwrap();
    let output = rendered["output"].as_array().unwrap();
    assert_eq!(output[0]["type"], "function_call");
    assert_eq!(output[0]["name"], "wait");
    assert_eq!(output[0]["namespace"], "functions");
    assert_eq!(output[0]["arguments"], "{\"ms\":10}");
    assert_eq!(output[1]["type"], "custom_tool_call");
    assert_eq!(output[1]["name"], "exec");
    assert_eq!(output[1]["namespace"], "functions");
    assert_eq!(output[1]["input"], "console.log(1);");
    assert!(output[1].get("arguments").is_none());
    assert_eq!(output[2]["type"], "function_call");
    assert_eq!(output[2]["name"], "js");
    assert_eq!(output[2]["namespace"], "mcp__node_repl");

    let mut encoder =
        entry::build_encoder_with_tools(OPENAI_RESPONSES, "alias", &ir.tools).unwrap();
    let mut raw = String::new();
    raw.push_str(&encoder.encode(&StreamEvent::MessageStart {
        id: "resp_s".to_owned(),
        model: "up".to_owned(),
    }));
    raw.push_str(&encoder.encode(&StreamEvent::ToolCallDelta {
        index: 0,
        id: Some("call_wait".to_owned()),
        name: Some("functions__wait".to_owned()),
        arguments_delta: "{\"ms\":".to_owned(),
        signature: None,
    }));
    raw.push_str(&encoder.encode(&StreamEvent::ToolCallDelta {
        index: 0,
        id: None,
        name: None,
        arguments_delta: "10}".to_owned(),
        signature: None,
    }));
    raw.push_str(&encoder.encode(&StreamEvent::ToolCallDelta {
        index: 1,
        id: Some("call_exec".to_owned()),
        name: Some("functions__exec".to_owned()),
        arguments_delta: "{\"input\":\"console.log(1);\"}".to_owned(),
        signature: None,
    }));
    raw.push_str(&encoder.finish());
    let frames = parse_frames(&raw);
    let added: Vec<&Value> = frames
        .iter()
        .filter(|(event, _)| event.as_deref() == Some("response.output_item.added"))
        .map(|(_, data)| data)
        .collect();
    assert_eq!(added.len(), 2);
    assert_eq!(added[0]["item"]["type"], "function_call");
    assert_eq!(added[0]["item"]["name"], "wait");
    assert_eq!(added[0]["item"]["namespace"], "functions");
    assert_eq!(added[1]["item"]["type"], "custom_tool_call");
    assert_eq!(added[1]["item"]["name"], "exec");
    assert_eq!(added[1]["item"]["namespace"], "functions");
    let done: Vec<&Value> = frames
        .iter()
        .filter(|(event, _)| event.as_deref() == Some("response.output_item.done"))
        .map(|(_, data)| data)
        .collect();
    assert_eq!(done[0]["item"]["type"], "function_call");
    assert_eq!(done[0]["item"]["arguments"], "{\"ms\":10}");
    assert_eq!(done[1]["item"]["type"], "custom_tool_call");
    assert_eq!(done[1]["item"]["input"], "console.log(1);");
    assert!(frames.iter().any(|(event, data)| {
        event.as_deref() == Some("response.custom_tool_call_input.done")
            && data["input"] == "console.log(1);"
    }));
    assert!(!frames.iter().any(|(event, data)| {
        event.as_deref() == Some("response.function_call_arguments.delta")
            && data["item_id"] == "ctc_call_exec"
    }));
}

#[test]
fn responses_hosted_tools_are_dropped_on_canonical_conversion() {
    let ir = entry::parse_request(
        OPENAI_RESPONSES,
        &json!({
            "model": "m",
            "input": "hi",
            "tools": [
                {"type": "function", "name": "f", "parameters": {"type": "object", "properties": {}}},
                {"type": "web_search"},
                {"type": "tool_search", "execution": "client", "description": "search", "parameters": {"type": "object"}}
            ]
        }),
    )
    .unwrap();
    assert_eq!(ir.tools.len(), 1);
    assert_eq!(ir.tools[0].name, "f");
    assert_eq!(
        ir.unsupported_tools,
        vec![
            "tools[].type=web_search".to_owned(),
            "tools[].type=tool_search".to_owned()
        ]
    );
    assert!(matches!(
        check_request(&ir, OPENAI_RESPONSES, OPENAI_CHAT),
        Err(ProtoError::UnsupportedCapability { field, .. }) if field == "tools[].type=web_search"
    ));
    let built = upstream::build_request_with_report(OPENAI_CHAT, &ir, "up", false).unwrap();
    let tool_names: Vec<&str> = built.body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect();
    assert_eq!(tool_names, vec!["f"]);
    assert_eq!(
        built.dropped_fields,
        vec![
            "tools[].type=web_search".to_owned(),
            "tools[].type=tool_search".to_owned()
        ]
    );
}

#[test]
fn canonical_builders_drop_extra_fields_and_report() {
    let cases = [
        (
            OPENAI_CHAT,
            json!({
                "model": "m",
                "messages": [{"role": "user", "content": "hi"}],
                "seed": 7
            }),
            "seed",
        ),
        (
            OPENAI_RESPONSES,
            json!({
                "model": "m",
                "input": "hi",
                "truncation": "auto"
            }),
            "truncation",
        ),
        (
            ANTHROPIC_MESSAGES,
            json!({
                "model": "m",
                "max_tokens": 64,
                "messages": [{"role": "user", "content": "hi"}],
                "container": {"id": "container-1"}
            }),
            "container",
        ),
    ];
    for (entry_protocol, body, expected_field) in cases {
        let ir = entry::parse_request(entry_protocol, &body).unwrap();
        assert!(
            ir.extra.contains_key(expected_field),
            "{entry_protocol}: {expected_field} should be collected into extra"
        );
        for upstream_protocol in PROTOCOLS {
            let built = upstream::build_request_with_report(upstream_protocol, &ir, "up", false)
                .unwrap_or_else(|err| panic!("{entry_protocol} -> {upstream_protocol}: {err}"));
            assert!(
                built.body.get(expected_field).is_none(),
                "{entry_protocol} -> {upstream_protocol}: {expected_field} should be dropped"
            );
            assert_eq!(
                built.dropped_fields,
                vec![expected_field.to_owned()],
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
