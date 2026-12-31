//! Gemini generateContent 原生协议与 chat/responses/anthropic 互转测试。

use mf_proto::capabilities::{check_request, entry_capabilities, upstream_capabilities};
use mf_proto::entry;
use mf_proto::error::ProtocolError;
use mf_proto::ir::{
    ChatRequest, ContentBlock, FinishReason, StreamEvent, ThinkingConfig, ToolChoice,
    GEMINI_GENERATE_CONTENT, OPENAI_CHAT, OPENAI_RESPONSES,
};
use mf_proto::upstream;
use serde_json::{json, Value};

const ANTHROPIC_MESSAGES: &str = mf_proto::ANTHROPIC_MESSAGES;

fn gemini_entry_body() -> Value {
    json!({
        "model": "alias-model",
        "stream": false,
        "systemInstruction": {"parts": [{"text": "You are helpful."}]},
        "contents": [
            {"role": "user", "parts": [{"text": "hello"}]},
            {"role": "model", "parts": [{"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}]},
            {"role": "user", "parts": [{"functionResponse": {"name": "get_weather", "response": {"temp": 20}}}]}
        ],
        "tools": [{"functionDeclarations": [{
            "name": "get_weather",
            "description": "Get weather",
            "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
        }]}],
        "toolConfig": {"functionCallingConfig": {"mode": "AUTO"}},
        "generationConfig": {
            "temperature": 0.5,
            "topP": 0.9,
            "topK": 40,
            "maxOutputTokens": 2048,
            "stopSequences": ["END"],
            "thinkingConfig": {"thinkingBudget": 1024, "includeThoughts": true}
        }
    })
}

fn chat_entry_body() -> Value {
    json!({
        "model": "alias-model",
        "messages": [
            {"role": "system", "content": "You are helpful."},
            {"role": "user", "content": [
                {"type": "text", "text": "hello"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}
            ]},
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
        "tool_choice": "required",
        "temperature": 0.5,
        "top_p": 0.9,
        "max_tokens": 2048,
        "stop": ["END"],
        "reasoning_effort": "high",
        "stream": true
    })
}

fn responses_entry_body() -> Value {
    json!({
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
        "max_output_tokens": 2048,
        "reasoning": {"effort": "low"},
        "stream": true
    })
}

fn anthropic_entry_body() -> Value {
    json!({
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
        "max_tokens": 2048,
        "thinking": {"type": "enabled", "budget_tokens": 1024},
        "stream": true
    })
}

#[test]
fn gemini_entry_parses_native_request_and_translates_to_openai_protocols() {
    let ir = entry::parse_request(GEMINI_GENERATE_CONTENT, &gemini_entry_body()).unwrap();
    assert_eq!(ir.model, "alias-model");
    assert_eq!(ir.system.len(), 1);
    assert_eq!(ir.system[0].text, "You are helpful.");
    assert_eq!(ir.messages.len(), 3);
    assert!(
        matches!(&ir.messages[0].content[0], ContentBlock::Text { text, .. } if text == "hello")
    );
    assert!(matches!(
        &ir.messages[1].content[0],
        ContentBlock::ToolUse { id, name, input, .. } if id == "call_0" && name == "get_weather" && input["city"] == "Paris"
    ));
    assert!(matches!(
        &ir.messages[2].content[0],
        ContentBlock::ToolResult { tool_use_id, content, is_error, .. }
            if tool_use_id == "call_0" && content == "{\"temp\":20}" && !is_error
    ));
    assert_eq!(ir.tools.len(), 1);
    assert_eq!(ir.tools[0].name, "get_weather");
    assert_eq!(ir.tool_choice, Some(ToolChoice::Auto));
    assert_eq!(ir.temperature, Some(0.5));
    assert_eq!(ir.top_p, Some(0.9));
    assert_eq!(ir.top_k, Some(40));
    assert_eq!(ir.max_tokens, Some(2048));
    assert_eq!(ir.stop, vec!["END".to_owned()]);
    assert_eq!(ir.thinking, Some(ThinkingConfig::from_budget(1024)));

    let chat = upstream::build_request_with_report(OPENAI_CHAT, &ir, "up-chat", false).unwrap();
    assert_eq!(chat.body["model"], "up-chat");
    assert_eq!(chat.body["messages"][0]["role"], "system");
    assert_eq!(chat.body["messages"][0]["content"], "You are helpful.");
    assert_eq!(chat.body["messages"][1]["content"], "hello");
    assert_eq!(chat.body["messages"][2]["tool_calls"][0]["id"], "call_0");
    assert_eq!(
        chat.body["messages"][2]["tool_calls"][0]["function"]["name"],
        "get_weather"
    );
    assert_eq!(chat.body["messages"][3]["role"], "tool");
    assert_eq!(chat.body["messages"][3]["tool_call_id"], "call_0");
    assert_eq!(chat.body["messages"][3]["content"], "{\"temp\":20}");
    assert_eq!(chat.body["tools"][0]["function"]["name"], "get_weather");
    assert_eq!(chat.body["tool_choice"], "auto");
    assert_eq!(chat.body["temperature"], 0.5);
    assert_eq!(chat.body["top_p"], 0.9);
    assert_eq!(chat.body["max_tokens"], 2048);
    assert_eq!(chat.body["stop"], "END");
    assert_eq!(chat.body["reasoning_effort"], "low");
    assert!(chat.dropped_fields.contains(&"top_k".to_owned()));

    let responses =
        upstream::build_request_with_report(OPENAI_RESPONSES, &ir, "up-resp", false).unwrap();
    assert_eq!(responses.body["instructions"], "You are helpful.");
    assert_eq!(responses.body["input"][0]["role"], "user");
    assert_eq!(responses.body["input"][1]["type"], "function_call");
    assert_eq!(responses.body["input"][1]["call_id"], "call_0");
    assert_eq!(responses.body["input"][2]["type"], "function_call_output");
    assert_eq!(responses.body["input"][2]["output"], "{\"temp\":20}");
    assert_eq!(responses.body["reasoning"]["effort"], "low");
    assert_eq!(responses.body["max_output_tokens"], 2048);
    assert!(responses.dropped_fields.contains(&"stop".to_owned()));
    assert!(responses.dropped_fields.contains(&"top_k".to_owned()));

    let anthropic =
        upstream::build_request_with_report(ANTHROPIC_MESSAGES, &ir, "up-anth", false).unwrap();
    assert_eq!(anthropic.body["system"], "You are helpful.");
    assert_eq!(anthropic.body["messages"][0]["content"][0]["text"], "hello");
    assert_eq!(
        anthropic.body["messages"][1]["content"][0]["type"],
        "tool_use"
    );
    assert_eq!(anthropic.body["messages"][1]["content"][0]["id"], "call_0");
    assert_eq!(
        anthropic.body["messages"][2]["content"][0]["type"],
        "tool_result"
    );
    assert_eq!(
        anthropic.body["messages"][2]["content"][0]["tool_use_id"],
        "call_0"
    );
    assert_eq!(anthropic.body["thinking"]["budget_tokens"], 1024);
    assert_eq!(anthropic.body["max_tokens"], 2048);
}

#[test]
fn chat_responses_and_anthropic_entries_translate_to_gemini_upstream() {
    let ir = entry::parse_request(OPENAI_CHAT, &chat_entry_body()).unwrap();
    let built =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-2.5-pro", true)
            .unwrap();
    assert!(built.body.get("model").is_none());
    assert!(built.body.get("stream").is_none());
    assert_eq!(
        built.body["systemInstruction"],
        json!({"parts": [{"text": "You are helpful."}]})
    );
    assert_eq!(
        built.body["contents"],
        json!([
            {"role": "user", "parts": [
                {"text": "hello"},
                {"inlineData": {"mimeType": "image/png", "data": "AAAA"}}
            ]},
            {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"name": "get_weather", "response": {"result": "sunny"}}}
            ]}
        ])
    );
    assert_eq!(
        built.body["tools"][0]["functionDeclarations"][0]["name"],
        "get_weather"
    );
    assert_eq!(
        built.body["toolConfig"],
        json!({"functionCallingConfig": {"mode": "ANY"}})
    );
    assert_eq!(built.body["generationConfig"]["temperature"], 0.5);
    assert_eq!(built.body["generationConfig"]["topP"], 0.9);
    assert_eq!(built.body["generationConfig"]["maxOutputTokens"], 2048);
    assert_eq!(
        built.body["generationConfig"]["stopSequences"],
        json!(["END"])
    );
    assert_eq!(
        built.body["generationConfig"]["thinkingConfig"],
        json!({"includeThoughts": true, "thinkingBudget": 4096})
    );
    assert!(built.dropped_fields.is_empty());

    let gemini3 =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-3-pro", true)
            .unwrap();
    assert_eq!(
        gemini3.body["generationConfig"]["thinkingConfig"],
        json!({"includeThoughts": true, "thinkingLevel": "high"})
    );

    let responses_ir = entry::parse_request(OPENAI_RESPONSES, &responses_entry_body()).unwrap();
    let responses_built = upstream::build_request_with_report(
        GEMINI_GENERATE_CONTENT,
        &responses_ir,
        "gemini-2.5-pro",
        true,
    )
    .unwrap();
    assert_eq!(
        responses_built.body["systemInstruction"],
        json!({"parts": [{"text": "You are helpful."}]})
    );
    assert_eq!(
        responses_built.body["contents"][1],
        json!({"role": "model", "parts": [
            {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
        ]})
    );
    assert_eq!(
        responses_built.body["contents"][2],
        json!({"role": "user", "parts": [
            {"functionResponse": {"name": "get_weather", "response": {"result": "sunny"}}}
        ]})
    );
    assert_eq!(
        responses_built.body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        1024
    );

    let anthropic_ir = entry::parse_request(ANTHROPIC_MESSAGES, &anthropic_entry_body()).unwrap();
    let anthropic_built = upstream::build_request_with_report(
        GEMINI_GENERATE_CONTENT,
        &anthropic_ir,
        "gemini-2.5-pro",
        true,
    )
    .unwrap();
    assert_eq!(
        anthropic_built.body["contents"],
        json!([
            {"role": "user", "parts": [{"text": "hello"}]},
            {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"name": "get_weather", "response": {"result": "sunny"}}}
            ]}
        ])
    );
    assert_eq!(
        anthropic_built.body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        1024
    );
}

#[test]
fn gemini_upstream_response_renders_all_entry_protocols_with_raw_usage() {
    let body = json!({
        "candidates": [{
            "content": {"role": "model", "parts": [
                {"text": "thinking...", "thought": true, "thoughtSignature": "sig-1"},
                {"text": "hello"},
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]},
            "finishReason": "STOP",
            "index": 0
        }],
        "usageMetadata": {
            "promptTokenCount": 100,
            "candidatesTokenCount": 50,
            "totalTokenCount": 150,
            "cachedContentTokenCount": 20,
            "thoughtsTokenCount": 10
        },
        "modelVersion": "gemini-2.5-pro",
        "responseId": "resp-1"
    });
    let parsed = upstream::parse_response(GEMINI_GENERATE_CONTENT, &body).unwrap();
    assert_eq!(parsed.id, "resp-1");
    assert_eq!(parsed.model, "gemini-2.5-pro");
    assert_eq!(parsed.finish_reason, FinishReason::Stop);
    assert_eq!(parsed.usage_raw["promptTokenCount"], 100);
    assert!(matches!(
        &parsed.content[0],
        ContentBlock::Thinking { thinking, signature }
            if thinking == "thinking..." && signature.as_deref() == Some("sig-1")
    ));
    assert!(matches!(&parsed.content[1], ContentBlock::Text { text, .. } if text == "hello"));
    assert!(matches!(
        &parsed.content[2],
        ContentBlock::ToolUse { id, name, input, .. } if id == "call_0" && name == "get_weather" && input["city"] == "Paris"
    ));

    let chat = entry::render_response(OPENAI_CHAT, &parsed).unwrap();
    assert_eq!(chat["choices"][0]["message"]["content"], "hello");
    assert_eq!(
        chat["choices"][0]["message"]["reasoning_content"],
        "thinking..."
    );
    assert_eq!(
        chat["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
        "get_weather"
    );
    assert_eq!(chat["choices"][0]["finish_reason"], "stop");
    assert_eq!(chat["usage"]["prompt_tokens"], 100);
    assert_eq!(chat["usage"]["completion_tokens"], 60);
    assert_eq!(chat["usage"]["total_tokens"], 150);
    assert_eq!(chat["usage"]["prompt_tokens_details"]["cached_tokens"], 20);
    assert_eq!(
        chat["usage"]["completion_tokens_details"]["reasoning_tokens"],
        10
    );

    let responses = entry::render_response(OPENAI_RESPONSES, &parsed).unwrap();
    assert_eq!(responses["status"], "completed");
    let output = responses["output"].as_array().unwrap();
    assert!(output
        .iter()
        .any(|item| item["type"] == "function_call" && item["name"] == "get_weather"));
    assert_eq!(responses["usage"]["input_tokens"], 100);
    assert_eq!(responses["usage"]["output_tokens"], 60);
    assert_eq!(responses["usage"]["total_tokens"], 150);
    assert_eq!(
        responses["usage"]["output_tokens_details"]["reasoning_tokens"],
        10
    );

    let anthropic = entry::render_response(ANTHROPIC_MESSAGES, &parsed).unwrap();
    assert_eq!(anthropic["content"][0]["type"], "thinking");
    assert_eq!(anthropic["content"][0]["signature"], "sig-1");
    assert_eq!(anthropic["content"][1]["text"], "hello");
    assert_eq!(anthropic["content"][2]["type"], "tool_use");
    assert_eq!(anthropic["stop_reason"], "end_turn");
    assert_eq!(anthropic["usage"]["input_tokens"], 80);
    assert_eq!(anthropic["usage"]["output_tokens"], 60);
    assert_eq!(anthropic["usage"]["cache_read_input_tokens"], 20);
    assert_eq!(
        anthropic["usage"]["output_tokens_details"]["thinking_tokens"],
        10
    );

    let gemini = entry::render_response(GEMINI_GENERATE_CONTENT, &parsed).unwrap();
    assert_eq!(gemini["candidates"][0]["finishReason"], "STOP");
    assert_eq!(
        gemini["candidates"][0]["content"]["parts"][0]["thought"],
        true
    );
    assert_eq!(
        gemini["candidates"][0]["content"]["parts"][0]["thoughtSignature"],
        "sig-1"
    );
    assert_eq!(
        gemini["candidates"][0]["content"]["parts"][1]["text"],
        "hello"
    );
    assert_eq!(
        gemini["candidates"][0]["content"]["parts"][2]["functionCall"]["name"],
        "get_weather"
    );
    assert_eq!(gemini["usageMetadata"]["promptTokenCount"], 100);
    assert_eq!(gemini["usageMetadata"]["candidatesTokenCount"], 50);
    assert_eq!(gemini["usageMetadata"]["thoughtsTokenCount"], 10);
    assert_eq!(gemini["usageMetadata"]["cachedContentTokenCount"], 20);
    assert_eq!(gemini["usageMetadata"]["totalTokenCount"], 150);
}

#[test]
fn chat_and_responses_upstream_responses_render_gemini_entry() {
    let chat_body = json!({
        "id": "chatcmpl-1",
        "model": "up-chat",
        "choices": [{
            "index": 0,
            "message": {
                "role": "assistant",
                "content": "hello",
                "reasoning_content": "think",
                "tool_calls": [{
                    "id": "call_9",
                    "type": "function",
                    "function": {"name": "get_weather", "arguments": "{\"city\":\"Paris\"}"}
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": {
            "prompt_tokens": 100,
            "completion_tokens": 50,
            "total_tokens": 150,
            "prompt_tokens_details": {"cached_tokens": 20},
            "completion_tokens_details": {"reasoning_tokens": 10}
        }
    });
    let parsed = upstream::parse_response(OPENAI_CHAT, &chat_body).unwrap();
    let rendered = entry::render_response(GEMINI_GENERATE_CONTENT, &parsed).unwrap();
    let parts = rendered["candidates"][0]["content"]["parts"]
        .as_array()
        .unwrap();
    assert_eq!(parts[0]["thought"], true);
    assert_eq!(parts[0]["text"], "think");
    assert_eq!(parts[1]["text"], "hello");
    assert_eq!(parts[2]["functionCall"]["name"], "get_weather");
    assert_eq!(parts[2]["functionCall"]["args"]["city"], "Paris");
    assert_eq!(rendered["candidates"][0]["finishReason"], "STOP");
    assert_eq!(rendered["usageMetadata"]["promptTokenCount"], 100);
    assert_eq!(rendered["usageMetadata"]["candidatesTokenCount"], 40);
    assert_eq!(rendered["usageMetadata"]["thoughtsTokenCount"], 10);
    assert_eq!(rendered["usageMetadata"]["cachedContentTokenCount"], 20);
    assert_eq!(rendered["usageMetadata"]["totalTokenCount"], 150);
}

fn decode_all(protocol: &str, chunks: &[Value]) -> Vec<StreamEvent> {
    let mut decoder = upstream::build_decoder(protocol).unwrap();
    let mut events = Vec::new();
    for chunk in chunks {
        events.extend(decoder.decode(&chunk.to_string()));
    }
    events.extend(decoder.finish());
    events
}

#[test]
fn gemini_streaming_decodes_and_renders_to_entry_protocols() {
    let chunks = [
        json!({
            "responseId": "r1",
            "modelVersion": "gemini-2.5-pro",
            "candidates": [{"content": {"role": "model", "parts": [{"text": "hel"}]}}]
        }),
        json!({
            "candidates": [{"content": {"role": "model", "parts": [
                {"text": "lo"},
                {"text": "think", "thought": true, "thoughtSignature": "sig-s"}
            ]}}]
        }),
        json!({
            "candidates": [{
                "content": {"role": "model", "parts": [
                    {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
                ]},
                "finishReason": "STOP"
            }],
            "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "totalTokenCount": 15}
        }),
    ];
    let events = decode_all(GEMINI_GENERATE_CONTENT, &chunks);
    assert!(matches!(
        &events[0],
        StreamEvent::MessageStart { id, model } if id == "r1" && model == "gemini-2.5-pro"
    ));
    assert!(events
        .iter()
        .any(|event| matches!(event, StreamEvent::ContentDelta { text } if text == "hel")));
    assert!(events
        .iter()
        .any(|event| matches!(event, StreamEvent::ContentDelta { text } if text == "lo")));
    assert!(events.iter().any(
        |event| matches!(event, StreamEvent::ThinkingDelta { thinking } if thinking == "think")
    ));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::ThinkingSignatureDelta { signature } if signature == "sig-s"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::ToolCallDelta { index: 0, name: Some(name), .. } if name == "get_weather"
    )));
    assert!(events
        .iter()
        .any(|event| matches!(event, StreamEvent::Usage(raw) if raw["promptTokenCount"] == 10)));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::MessageStop {
            finish_reason: Some(FinishReason::Stop)
        }
    )));

    for protocol in [
        OPENAI_CHAT,
        OPENAI_RESPONSES,
        ANTHROPIC_MESSAGES,
        GEMINI_GENERATE_CONTENT,
    ] {
        let mut encoder = entry::build_encoder(protocol, "alias-model").unwrap();
        let mut rendered = String::new();
        for event in &events {
            rendered.push_str(&encoder.encode(event));
        }
        rendered.push_str(&encoder.finish());
        assert!(!rendered.is_empty(), "{protocol}");
        match protocol {
            OPENAI_CHAT => {
                assert!(rendered.contains("\"content\":\"hel\""));
                assert!(rendered.contains("\"content\":\"lo\""));
                assert!(rendered.contains("get_weather"));
                assert!(rendered.contains("\"finish_reason\":\"stop\""));
                assert!(rendered.contains("\"prompt_tokens\":10"));
                assert!(rendered.contains("[DONE]"));
            }
            OPENAI_RESPONSES => {
                assert!(rendered.contains("response.output_text.delta"));
                assert!(rendered.contains("response.completed"));
            }
            ANTHROPIC_MESSAGES => {
                assert!(rendered.contains("content_block_delta"));
                assert!(rendered.contains("message_stop"));
                assert!(rendered.contains("tool_use"));
            }
            GEMINI_GENERATE_CONTENT => {
                assert!(rendered.contains("\"text\":\"hel\""));
                assert!(rendered.contains("\"thought\":true"));
                assert!(rendered.contains("get_weather"));
                assert!(rendered.contains("\"finishReason\":\"STOP\""));
                assert!(rendered.contains("\"promptTokenCount\":10"));
            }
            _ => {}
        }
    }
}

#[test]
fn chat_stream_renders_gemini_entry_sse() {
    let chunks = [
        json!({"id": "c1", "model": "up-chat", "choices": [{"index": 0, "delta": {"role": "assistant", "content": "hel"}}]}),
        json!({"id": "c1", "model": "up-chat", "choices": [{"index": 0, "delta": {"content": "lo"}, "finish_reason": "stop"}]}),
        json!({"id": "c1", "model": "up-chat", "choices": [], "usage": {"prompt_tokens": 7, "completion_tokens": 3, "total_tokens": 10}}),
    ];
    let events = decode_all(OPENAI_CHAT, &chunks);
    let mut encoder = entry::build_encoder(GEMINI_GENERATE_CONTENT, "alias-model").unwrap();
    let mut rendered = String::new();
    for event in &events {
        rendered.push_str(&encoder.encode(event));
    }
    rendered.push_str(&encoder.finish());
    let frames: Vec<Value> = rendered
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|payload| serde_json::from_str(payload).ok())
        .collect();
    let texts: String = frames
        .iter()
        .filter_map(|frame| frame.pointer("/candidates/0/content/parts/0/text"))
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(texts, "hello");
    let last = frames.last().unwrap();
    assert_eq!(last["candidates"][0]["finishReason"], "STOP");
    assert_eq!(last["usageMetadata"]["promptTokenCount"], 7);
    assert_eq!(last["usageMetadata"]["candidatesTokenCount"], 3);
    assert_eq!(last["usageMetadata"]["totalTokenCount"], 10);
}

#[test]
fn gemini_entry_handles_tools_thinking_schema_images_and_errors() {
    let body = json!({
        "model": "alias-model",
        "contents": [{
            "role": "user",
            "parts": [
                {"text": "look"},
                {"inlineData": {"mimeType": "image/jpeg", "data": "BBBB"}},
                {"fileData": {"mimeType": "application/pdf", "fileUri": "https://example.test/a.pdf"}}
            ]
        }],
        "tools": [
            {"googleSearch": {}},
            {"functionDeclarations": [{"name": "lookup", "parametersJsonSchema": {"type": "object"}}]}
        ],
        "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": ["lookup"]}},
        "generationConfig": {
            "thinkingConfig": {"thinkingBudget": 0},
            "responseMimeType": "application/json",
            "responseSchema": {"type": "object", "properties": {"ok": {"type": "boolean"}}},
            "presencePenalty": 0.2
        },
        "safetySettings": [{"category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_NONE"}]
    });
    let ir = entry::parse_request(GEMINI_GENERATE_CONTENT, &body).unwrap();
    assert_eq!(ir.messages[0].content.len(), 3);
    assert!(matches!(
        &ir.messages[0].content[1],
        ContentBlock::Image { url, .. } if url == "data:image/jpeg;base64,BBBB"
    ));
    assert!(matches!(
        &ir.messages[0].content[2],
        ContentBlock::Image { url, .. } if url == "https://example.test/a.pdf"
    ));
    assert_eq!(ir.tools.len(), 1);
    assert_eq!(
        ir.unsupported_tools,
        vec!["tools[].googleSearch".to_owned()]
    );
    assert_eq!(
        ir.tool_choice,
        Some(ToolChoice::Tool {
            name: "lookup".to_owned()
        })
    );
    assert_eq!(ir.thinking, Some(ThinkingConfig::disabled()));
    assert!(matches!(
        &ir.response_format,
        Some(mf_proto::ir::ResponseFormat::JsonSchema { schema, .. }) if schema["properties"]["ok"]["type"] == "boolean"
    ));
    assert!(ir.extra.contains_key("generationConfig.presencePenalty"));
    assert!(ir.extra.contains_key("safetySettings"));

    let built =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-2.5-pro", false)
            .unwrap();
    assert!(built
        .dropped_fields
        .contains(&"tools[].googleSearch".to_owned()));
    assert!(built
        .dropped_fields
        .contains(&"generationConfig.presencePenalty".to_owned()));
    assert!(built.dropped_fields.contains(&"safetySettings".to_owned()));
    assert!(built.body["generationConfig"]
        .get("thinkingConfig")
        .is_none());
    assert_eq!(
        built.body["generationConfig"]["responseMimeType"],
        "application/json"
    );
    assert_eq!(
        built.body["generationConfig"]["responseJsonSchema"]["properties"]["ok"]["type"],
        "boolean"
    );

    let error = ProtocolError::new(400, "invalid_request_error", "invalid_request_error", "bad");
    let (status, rendered) = entry::render_error(GEMINI_GENERATE_CONTENT, &error);
    assert_eq!(status, 400);
    assert_eq!(rendered["error"]["code"], 400);
    assert_eq!(rendered["error"]["status"], "INVALID_ARGUMENT");
    assert_eq!(rendered["error"]["message"], "bad");

    let mapped = upstream::map_error(
        GEMINI_GENERATE_CONTENT,
        429,
        r#"{"error":{"code":429,"message":"quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#,
    );
    assert_eq!(mapped.http_status, 429);
    assert_eq!(mapped.code, "resource_exhausted");
    assert_eq!(mapped.message, "quota exceeded");
    assert_eq!(mapped.error_type, "rate_limit_error");

    let mut encoder = entry::build_encoder(GEMINI_GENERATE_CONTENT, "alias-model").unwrap();
    let frame = encoder.encode(&StreamEvent::Error(mapped));
    assert!(frame.contains("\"error\""));
    assert!(frame.contains("RESOURCE_EXHAUSTED"));
    assert!(encoder.finish().is_empty());
}

#[test]
fn gemini_capabilities_cover_stop_topk_and_tools() {
    let capabilities = entry_capabilities(GEMINI_GENERATE_CONTENT).unwrap();
    assert!(capabilities.stream && capabilities.tools && capabilities.vision);
    assert!(capabilities.reasoning && capabilities.stop && capabilities.top_k);
    assert_eq!(
        upstream_capabilities(GEMINI_GENERATE_CONTENT),
        Some(capabilities)
    );
    let request = ChatRequest {
        model: "m".to_owned(),
        stop: vec!["END".to_owned()],
        top_k: Some(10),
        ..ChatRequest::default()
    };
    assert!(check_request(&request, GEMINI_GENERATE_CONTENT, GEMINI_GENERATE_CONTENT).is_ok());
    assert!(check_request(&request, GEMINI_GENERATE_CONTENT, OPENAI_RESPONSES).is_err());
    // 入口能力也必须覆盖请求特性：OpenAI Chat 入口不支持 top_k。
    assert!(check_request(&request, OPENAI_CHAT, GEMINI_GENERATE_CONTENT).is_err());
    let stop_only = ChatRequest {
        model: "m".to_owned(),
        stop: vec!["END".to_owned()],
        ..ChatRequest::default()
    };
    assert!(check_request(&stop_only, OPENAI_CHAT, GEMINI_GENERATE_CONTENT).is_ok());
}

#[test]
fn gemini_thought_signature_survives_tool_round_trip() {
    let body = json!({
        "model": "alias-model",
        "contents": [
            {"role": "user", "parts": [{"text": "weather?"}]},
            {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}, "thoughtSignature": "sig-call-1"}
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"name": "get_weather", "response": {"temp": 20}}}
            ]}
        ],
        "tools": [{"functionDeclarations": [{"name": "get_weather"}]}]
    });
    let ir = entry::parse_request(GEMINI_GENERATE_CONTENT, &body).unwrap();
    assert!(matches!(
        &ir.messages[1].content[0],
        ContentBlock::ToolUse { signature, .. } if signature.as_deref() == Some("sig-call-1")
    ));
    let built =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-3-pro", false)
            .unwrap();
    assert_eq!(
        built.body["contents"][1]["parts"][0]["thoughtSignature"],
        "sig-call-1"
    );
    assert_eq!(
        built.body["contents"][1]["parts"][0]["functionCall"]["name"],
        "get_weather"
    );

    let parsed = upstream::parse_response(
        GEMINI_GENERATE_CONTENT,
        &json!({
            "candidates": [{"content": {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}, "thoughtSignature": "sig-call-2"}
            ]}, "finishReason": "STOP"}]
        }),
    )
    .unwrap();
    assert!(matches!(
        &parsed.content[0],
        ContentBlock::ToolUse { signature, .. } if signature.as_deref() == Some("sig-call-2")
    ));
    let rendered = entry::render_response(GEMINI_GENERATE_CONTENT, &parsed).unwrap();
    assert_eq!(
        rendered["candidates"][0]["content"]["parts"][0]["thoughtSignature"],
        "sig-call-2"
    );

    let events = decode_all(
        GEMINI_GENERATE_CONTENT,
        &[json!({
            "candidates": [{"content": {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}, "thoughtSignature": "sig-stream"}
            ]}, "finishReason": "STOP"}]
        })],
    );
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::ToolCallDelta { signature: Some(signature), .. } if signature == "sig-stream"
    )));
    let mut encoder = entry::build_encoder(GEMINI_GENERATE_CONTENT, "alias-model").unwrap();
    let mut streamed = String::new();
    for event in &events {
        streamed.push_str(&encoder.encode(event));
    }
    streamed.push_str(&encoder.finish());
    assert!(streamed.contains("\"thoughtSignature\":\"sig-stream\""));
}

#[test]
fn gemini_entry_tolerates_future_options_and_pairs_parallel_same_name_calls() {
    let body = json!({
        "model": "alias-model",
        "contents": [
            {"role": "user", "parts": [{"text": "two cities"}]},
            {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}},
                {"functionCall": {"name": "get_weather", "args": {"city": "Rome"}}}
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"name": "get_weather", "response": {"temp": 20}}},
                {"functionResponse": {"name": "get_weather", "response": {"temp": 25}}}
            ]}
        ],
        "toolConfig": {"functionCallingConfig": {"mode": "FUTURE_MODE"}},
        "generationConfig": {
            "candidateCount": 2,
            "responseMimeType": "text/x.enum",
            "seed": 7
        }
    });
    let ir = entry::parse_request(GEMINI_GENERATE_CONTENT, &body).unwrap();
    assert_eq!(ir.tool_choice, Some(ToolChoice::Auto));
    assert!(ir.extra.contains_key("generationConfig.candidateCount"));
    assert!(ir.extra.contains_key("generationConfig.responseMimeType"));
    assert!(ir.extra.contains_key("generationConfig.seed"));
    let ids: Vec<&str> = ir
        .messages
        .iter()
        .flat_map(|message| message.content.iter())
        .filter_map(|block| match block {
            ContentBlock::ToolUse { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let results: Vec<&str> = ir
        .messages
        .iter()
        .flat_map(|message| message.content.iter())
        .filter_map(|block| match block {
            ContentBlock::ToolResult { tool_use_id, .. } => Some(tool_use_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, vec!["call_0", "call_1"]);
    assert_eq!(results, vec!["call_0", "call_1"]);

    let built =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-2.5-pro", false)
            .unwrap();
    for field in [
        "generationConfig.candidateCount",
        "generationConfig.responseMimeType",
        "generationConfig.seed",
    ] {
        assert!(built.dropped_fields.contains(&field.to_owned()), "{field}");
    }
    assert!(built.body["generationConfig"]
        .get("candidateCount")
        .is_none());
    assert!(built.body["generationConfig"]
        .get("responseMimeType")
        .is_none());

    let budget_ir = ChatRequest {
        model: "m".to_owned(),
        thinking: Some(ThinkingConfig::from_budget(1024)),
        ..ChatRequest::default()
    };
    let gemini3 = upstream::build_request_with_report(
        GEMINI_GENERATE_CONTENT,
        &budget_ir,
        "gemini-3-pro",
        false,
    )
    .unwrap();
    assert_eq!(
        gemini3.body["generationConfig"]["thinkingConfig"],
        json!({"includeThoughts": true, "thinkingLevel": "low"})
    );
    let gemini25 = upstream::build_request_with_report(
        GEMINI_GENERATE_CONTENT,
        &budget_ir,
        "gemini-2.5-pro",
        false,
    )
    .unwrap();
    assert_eq!(
        gemini25.body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        1024
    );
}

#[test]
fn gemini_upstream_relays_tool_result_media_to_following_user_content() {
    let body = json!({
        "model": "alias-model",
        "max_tokens": 512,
        "messages": [
            {"role": "user", "content": [{"type": "text", "text": "show chart"}]},
            {"role": "assistant", "content": [
                {"type": "tool_use", "id": "call_1", "name": "render_chart", "input": {}}
            ]},
            {"role": "user", "content": [{
                "type": "tool_result",
                "tool_use_id": "call_1",
                "content": [
                    {"type": "text", "text": "chart"},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AAAA"}}
                ]
            }]}
        ],
        "tools": [{"name": "render_chart", "input_schema": {"type": "object"}}]
    });
    let ir = entry::parse_request(ANTHROPIC_MESSAGES, &body).unwrap();
    let built =
        upstream::build_request_with_report(GEMINI_GENERATE_CONTENT, &ir, "gemini-2.5-pro", false)
            .unwrap();
    let contents = built.body["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 3);
    let parts = contents[2]["parts"].as_array().unwrap();
    assert_eq!(parts[0]["functionResponse"]["name"], "render_chart");
    assert!(parts[1]["text"]
        .as_str()
        .unwrap()
        .contains("Attachments returned"));
    assert_eq!(parts[2]["inlineData"]["mimeType"], "image/png");
    assert_eq!(parts[2]["inlineData"]["data"], "AAAA");
    assert!(!built
        .dropped_fields
        .iter()
        .any(|field| field.contains("tool_result.media")));
}
