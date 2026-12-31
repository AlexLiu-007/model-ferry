//! OpenAPI 3.1.0 文档构建（手写 `serde_json::Value`，不引入额外依赖）。

use serde_json::{json, Value};

/// 构建 `GET /openapi.json` 返回的 OpenAPI 3.1.0 文档。
pub fn openapi_document() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "ModelFerry Gateway API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "ModelFerry 数据面网关（mf-gateway）：OpenAI 兼容入口 + 虚拟 Key 鉴权/限流 + 路由 fallback + usage/性能采集 + 计费定价 + Redis 热账本 + 事件。"
        },
        "servers": [{"url": "/"}],
        "tags": [
            {"name": "chat", "description": "OpenAI Chat Completions 兼容入口"},
            {"name": "responses", "description": "OpenAI Responses 入口（同协议透传或跨协议翻译）"},
            {"name": "messages", "description": "Anthropic Messages 入口（x-api-key 或 Bearer；同协议透传或跨协议翻译）"},
            {"name": "gemini", "description": "Gemini generateContent 原生入口（x-goog-api-key / ?key= / Bearer；同协议透传或跨协议翻译）"},
            {"name": "models", "description": "模型列表"},
            {"name": "health", "description": "健康检查"},
            {"name": "metrics", "description": "Prometheus 指标（可选 GATEWAY_METRICS_TOKEN 鉴权）"},
            {"name": "docs", "description": "API 文档"}
        ],
        "paths": {
            "/v1/chat/completions": {
                "post": {
                    "tags": ["chat"],
                    "summary": "Chat Completions",
                    "description": "OpenAI Chat Completions 兼容入口。`stream=true` 时返回 `text/event-stream`（同协议透传或跨协议翻译；透传时自动注入 `stream_options.include_usage=true` 若未显式设置）。鉴权：`Authorization: Bearer sk-mf-...`。错误体：OpenAI `{error:{message,type,param,code}}`。",
                    "security": [{"bearerAuth": []}],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {"$ref": "#/components/schemas/ChatCompletionRequest"},
                                "example": {
                                    "model": "test-model",
                                    "messages": [{"role": "user", "content": "hello"}],
                                    "stream": false,
                                    "max_tokens": 64
                                }
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "成功响应：非流式为 JSON，流式为 SSE 事件流。",
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/ChatCompletionResponse"},
                                    "example": {
                                        "id": "chatcmpl-1",
                                        "object": "chat.completion",
                                        "created": 1767225600,
                                        "model": "upstream-model",
                                        "choices": [{
                                            "index": 0,
                                            "message": {"role": "assistant", "content": "hello"},
                                            "finish_reason": "stop"
                                        }],
                                        "usage": {
                                            "prompt_tokens": 10,
                                            "completion_tokens": 5,
                                            "total_tokens": 15
                                        }
                                    }
                                },
                                "text/event-stream": {
                                    "schema": {
                                        "type": "string",
                                        "description": "SSE 事件流（`data: {...}\\n\\n`，最终 `data: [DONE]\\n\\n`；流式 usage chunk 带 `usage` 字段）。"
                                    },
                                    "example": "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\ndata: [DONE]\n\n"
                                }
                            }
                        },
                        "400": {"$ref": "#/components/responses/BadRequest"},
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "402": {"$ref": "#/components/responses/PaymentRequired"},
                        "403": {"$ref": "#/components/responses/Forbidden"},
                        "404": {"$ref": "#/components/responses/NotFound"},
                        "429": {"$ref": "#/components/responses/RateLimited"},
                        "501": {"description": "无可用协议路由（501 protocol_not_supported）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "500": {"$ref": "#/components/responses/InternalError"},
                        "502": {"$ref": "#/components/responses/BadGateway"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1/responses": {
                "post": {
                    "tags": ["responses"],
                    "summary": "OpenAI Responses",
                    "description": "OpenAI Responses 兼容入口。请求体使用 `input`/`instructions`/`max_output_tokens`/`tools`/`reasoning`；`stream=true` 时返回 Responses SSE 事件流（`response.created`/`response.output_text.delta`/`response.completed` 等）。若路由上游协议不含 `openai_responses`，网关按路由 `protocols`/`normalize_targets` 选择首个已实现上游协议经 IR 翻译；canonical 转换时目标协议不支持的字段（如 `stop`、`top_k`、未知顶层字段等）丢弃并记录 `dropped_fields`（网关日志与事件 `perf.dropped_fields`），同协议透传原样转发。鉴权：`Authorization: Bearer sk-mf-...`。错误体：OpenAI `{error:{message,type,param,code}}`。",
                    "security": [{"bearerAuth": []}],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {"$ref": "#/components/schemas/ResponsesRequest"},
                                "example": {
                                    "model": "test-model",
                                    "instructions": "You are helpful.",
                                    "input": "hello",
                                    "max_output_tokens": 64,
                                    "stream": false
                                }
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "成功响应：非流式 JSON 或 Responses SSE 事件流；`usage` 映射自上游原始 usage。",
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/ResponsesResponse"},
                                    "example": {
                                        "id": "resp_1",
                                        "object": "response",
                                        "status": "completed",
                                        "model": "upstream-model",
                                        "output": [{
                                            "type": "message",
                                            "id": "msg_1",
                                            "status": "completed",
                                            "role": "assistant",
                                            "content": [{"type": "output_text", "text": "hello", "annotations": []}]
                                        }],
                                        "output_text": "hello",
                                        "usage": {"input_tokens": 10, "output_tokens": 5, "total_tokens": 15}
                                    }
                                },
                                "text/event-stream": {
                                    "schema": {"type": "string", "description": "Responses SSE 事件流（`event: <type>\\ndata: {...}\\n\\n`，以 `response.completed` 收尾）。"},
                                    "example": "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"hello\"}\n\nevent: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{...}}\n\n"
                                }
                            }
                        },
                        "400": {"$ref": "#/components/responses/BadRequest"},
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "402": {"$ref": "#/components/responses/PaymentRequired"},
                        "403": {"$ref": "#/components/responses/Forbidden"},
                        "404": {"$ref": "#/components/responses/NotFound"},
                        "429": {"$ref": "#/components/responses/RateLimited"},
                        "500": {"$ref": "#/components/responses/InternalError"},
                        "501": {"description": "无可用协议路由（501 protocol_not_supported）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "502": {"$ref": "#/components/responses/BadGateway"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1/messages": {
                "post": {
                    "tags": ["messages"],
                    "summary": "Anthropic Messages",
                    "description": "Anthropic Messages 兼容入口。鉴权：`x-api-key: sk-mf-...`（推荐，兼容 `anthropic-version` 头）或 `Authorization: Bearer sk-mf-...`。请求体使用 `system`/`messages`/`max_tokens`/`stop_sequences`/`tools`/`thinking`；`stream=true` 返回 Anthropic SSE（`message_start`/`content_block_delta`/`message_delta`/`message_stop`）。canonical 转换时目标协议不支持的字段丢弃并记录 `dropped_fields`（网关日志与事件 `perf.dropped_fields`），同协议透传原样转发；入口结构/参数解析错误返回 400。错误体：`{type:\"error\",error:{type,message}}`。",
                    "security": [{"xApiKey": []}, {"bearerAuth": []}],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {"$ref": "#/components/schemas/MessagesRequest"},
                                "example": {
                                    "model": "test-model",
                                    "system": "You are helpful.",
                                    "messages": [{"role": "user", "content": "hello"}],
                                    "max_tokens": 64,
                                    "stream": false
                                }
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "成功响应：非流式 JSON 或 Anthropic SSE 事件流；`usage` 映射自上游原始 usage。",
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/MessagesResponse"},
                                    "example": {
                                        "id": "msg_1",
                                        "type": "message",
                                        "role": "assistant",
                                        "model": "upstream-model",
                                        "content": [{"type": "text", "text": "hello"}],
                                        "stop_reason": "end_turn",
                                        "stop_sequence": null,
                                        "usage": {"input_tokens": 10, "output_tokens": 5}
                                    }
                                },
                                "text/event-stream": {
                                    "schema": {"type": "string", "description": "Anthropic SSE 事件流（`event: <type>\\ndata: {...}\\n\\n`，以 `message_stop` 收尾）。"}
                                }
                            }
                        },
                        "400": {"description": "参数错误或无法解析/无法降级的结构错误（Anthropic 错误体）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "401": {"description": "无效或缺失 API Key（401 authentication_error）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "402": {"description": "余额不足（402 insufficient_quota）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "403": {"description": "Key/模型白名单/入口协议禁用（403）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "404": {"description": "模型不存在（404 model_not_found）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "429": {"description": "RPM/TPM 限流（429 rate_limit_error）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "500": {"description": "内部错误（500 api_error）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "501": {"description": "无可用协议路由（501 protocol_not_supported）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "502": {"description": "上游失败（502 api_error）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "503": {"description": "无快照/无可用渠道/计费后端不可用（503）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}}
                    }
                }
            },
            "/v1beta/models/{model}:generateContent": {
                "post": {
                    "tags": ["gemini"],
                    "summary": "Gemini generateContent",
                    "description": "Gemini generateContent 原生入口（模型名在 URL 路径，`:streamGenerateContent` 保持 SSE：`?alt=sse` 或省略 `alt`；其他 `alt` 返回 Gemini 格式 400）。鉴权：`x-goog-api-key: sk-mf-...` 或 `?key=sk-mf-...`（兼容 `Authorization: Bearer`）。请求体使用 `contents`/`systemInstruction`/`tools`/`toolConfig`/`generationConfig`；路由上游为 `gemini_generate_content` 时透传（请求体移除 `model`/`stream`，端点按模型与流式拼装），否则经 IR 翻译为 chat/responses/anthropic 上游并回译。错误体：`{error:{code,message,status}}`。",
                    "security": [{"xGoogApiKey": []}, {"bearerAuth": []}],
                    "parameters": [
                        {"name": "model", "in": "path", "required": true, "schema": {"type": "string"}, "description": "对外模型别名；动作后缀为 `:generateContent` 或 `:streamGenerateContent`"},
                        {"name": "alt", "in": "query", "required": false, "schema": {"type": "string", "enum": ["sse"]}, "description": "streamGenerateContent 流式 SSE：`alt=sse` 或省略保持 SSE；其他值返回 Gemini 格式 400"},
                        {"name": "key", "in": "query", "required": false, "schema": {"type": "string"}, "description": "虚拟 Key（等价 `x-goog-api-key`）"}
                    ],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {"type": "object", "additionalProperties": true},
                                "example": {
                                    "systemInstruction": {"parts": [{"text": "You are helpful."}]},
                                    "contents": [{"role": "user", "parts": [{"text": "hello"}]}],
                                    "generationConfig": {"maxOutputTokens": 64}
                                }
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "成功响应：非流式 GenerateContentResponse JSON，流式为 `data: <GenerateContentResponse>\\n\\n` SSE 分块。",
                            "content": {
                                "application/json": {
                                    "schema": {"type": "object", "additionalProperties": true},
                                    "example": {
                                        "candidates": [{
                                            "index": 0,
                                            "content": {"role": "model", "parts": [{"text": "hello"}]},
                                            "finishReason": "STOP"
                                        }],
                                        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "totalTokenCount": 15}
                                    }
                                },
                                "text/event-stream": {
                                    "schema": {"type": "string", "description": "Gemini SSE（`data: {...}\\n\\n`，末块带 finishReason 与 usageMetadata）。"}
                                }
                            }
                        },
                        "400": {"description": "参数错误（Gemini `{error:{code,message,status}}`）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "401": {"description": "无效或缺失 API Key（401 UNAUTHENTICATED）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "402": {"description": "余额不足（402 RESOURCE_EXHAUSTED）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "403": {"description": "Key/模型白名单/入口协议禁用（403 PERMISSION_DENIED）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "404": {"description": "端点/模型不存在（404 NOT_FOUND）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "429": {"description": "RPM/TPM 限流（429 RESOURCE_EXHAUSTED）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "500": {"description": "内部错误（500 INTERNAL）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "501": {"description": "无可用协议路由（501 UNIMPLEMENTED）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "502": {"description": "上游失败（502）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}},
                        "503": {"description": "无快照/无可用渠道/计费后端不可用（503 UNAVAILABLE）", "headers": {"x-trace-id": {"$ref": "#/components/headers/TraceId"}, "x-request-id": {"$ref": "#/components/headers/RequestId"}}}
                    }
                }
            },
            "/v1/models/{model}": {
                "get": {
                    "tags": ["models"],
                    "summary": "Retrieve Model",
                    "description": "OpenAI 单模型格式；按当前 Key `allowed_models` 过滤，不可见/未上架返回 404。鉴权兼容 `Authorization: Bearer`、`x-api-key`、`x-goog-api-key` 与 `?key=`。",
                    "security": [{"bearerAuth": []}, {"xApiKey": []}, {"xGoogApiKey": []}],
                    "parameters": [
                        {"name": "model", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "key", "in": "query", "required": false, "schema": {"type": "string"}, "description": "虚拟 Key"}
                    ],
                    "responses": {
                        "200": {
                            "description": "单模型对象",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Model"}}}
                        },
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "404": {"$ref": "#/components/responses/NotFound"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1/messages/count_tokens": {
                "post": {
                    "tags": ["messages"],
                    "summary": "Anthropic count_tokens（近似估算）",
                    "description": "按现有虚拟 Key 鉴权（`x-api-key` 或 Bearer）并校验模型白名单，使用网关字符/媒体启发式估算器返回 `{input_tokens}`；**为近似估算，不等同 Anthropic 官方 tokenizer**。",
                    "security": [{"xApiKey": []}, {"bearerAuth": []}],
                    "requestBody": {
                        "required": true,
                        "content": {"application/json": {"schema": {"$ref": "#/components/schemas/MessagesRequest"}}}
                    },
                    "responses": {
                        "200": {
                            "description": "近似 input token 数",
                            "content": {"application/json": {"schema": {"type": "object", "required": ["input_tokens"], "properties": {"input_tokens": {"type": "integer"}}}}}
                        },
                        "400": {"$ref": "#/components/responses/BadRequest"},
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "403": {"$ref": "#/components/responses/Forbidden"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1beta/models": {
                "get": {
                    "tags": ["gemini"],
                    "summary": "Gemini List Models",
                    "description": "返回 `{models:[{name:\"models/<alias>\",displayName,...}]}`；按 Key `allowed_models` 与 active/listed 过滤。鉴权兼容 `x-goog-api-key`、Bearer 与 `?key=`。",
                    "security": [{"xGoogApiKey": []}, {"bearerAuth": []}],
                    "parameters": [
                        {"name": "key", "in": "query", "required": false, "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Gemini 模型列表", "content": {"application/json": {"schema": {"type": "object", "additionalProperties": true}}}},
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1beta/models/{model}": {
                "get": {
                    "tags": ["gemini"],
                    "summary": "Gemini Get Model",
                    "description": "按 `models/<alias>` 或裸别名返回单个 Gemini 模型对象；不可见/未上架返回 Gemini 格式 404。",
                    "security": [{"xGoogApiKey": []}, {"bearerAuth": []}],
                    "parameters": [
                        {"name": "model", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "key", "in": "query", "required": false, "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Gemini 模型对象", "content": {"application/json": {"schema": {"type": "object", "additionalProperties": true}}}},
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "404": {"$ref": "#/components/responses/NotFound"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1/models": {
                "get": {
                    "tags": ["models"],
                    "summary": "List Models",
                    "description": "返回当前 API Key 可访问的 active 已上架模型列表（按 `allowed_models` 过滤；空数组拒绝所有模型）。鉴权兼容 `Authorization: Bearer`、`x-api-key`、`x-goog-api-key` 与 `?key=`。",
                    "security": [{"bearerAuth": []}, {"xApiKey": []}, {"xGoogApiKey": []}],
                    "responses": {
                        "200": {
                            "description": "模型列表",
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/ModelList"},
                                    "example": {
                                        "object": "list",
                                        "data": [{
                                            "id": "test-model",
                                            "object": "model",
                                            "created": 1767225600,
                                            "owned_by": "tester",
                            "description": "test alias",
                            "thinking_enabled": true,
                            "reasoning_effort": "high",
                            "supported_entry_protocols": ["openai_chat", "openai_responses", "anthropic_messages", "gemini_generate_content"],
                            "limit": {"context": 1000000, "output": 128000},
                            "modalities": {"input": ["text"], "output": ["text"]}
                        }]
                                    }
                                }
                            }
                        },
                        "401": {"$ref": "#/components/responses/Unauthorized"},
                        "403": {"$ref": "#/components/responses/Forbidden"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/healthz": {
                "get": {
                    "tags": ["health"],
                    "summary": "Health check",
                    "responses": {
                        "200": {
                            "description": "网关进程存活",
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/HealthResponse"},
                                    "example": {"status": "ok"}
                                }
                            }
                        }
                    }
                }
            },
            "/livez": {
                "get": {
                    "tags": ["health"],
                    "summary": "Liveness",
                    "responses": {
                        "200": {
                            "description": "存活",
                            "content": {"text/plain": {"schema": {"type": "string"}, "example": "ok"}}
                        }
                    }
                }
            },
            "/readyz": {
                "get": {
                    "tags": ["health"],
                    "summary": "Readiness",
                    "description": "已加载配置快照返回 200；无快照 fail-closed 返回 503。",
                    "responses": {
                        "200": {
                            "description": "就绪",
                            "content": {"text/plain": {"schema": {"type": "string"}, "example": "ready"}}
                        },
                        "503": {
                            "description": "快照未加载",
                            "content": {"text/plain": {"schema": {"type": "string"}, "example": "snapshot not loaded"}}
                        }
                    }
                }
            },
            "/metrics": {
                "get": {
                    "tags": ["metrics"],
                    "summary": "Prometheus metrics",
                    "description": "设置 `GATEWAY_METRICS_TOKEN` 后需 `Authorization: Bearer <token>` 或 `X-Metrics-Token: <token>`；未设置保持匿名兼容。",
                    "responses": {
                        "200": {
                            "description": "Prometheus 文本格式指标（请求/错误/TTFT/duration/inflight/queue/tokens）",
                            "content": {
                                "text/plain": {
                                    "schema": {"type": "string"},
                                    "example": "# TYPE mf_gateway_inflight gauge\nmf_gateway_inflight 0\n"
                                }
                            }
                        },
                        "401": {"$ref": "#/components/responses/Unauthorized"}
                    }
                }
            },
            "/docs": {
                "get": {
                    "tags": ["docs"],
                    "summary": "API documentation (Swagger UI)",
                    "responses": {
                        "200": {
                            "description": "Swagger UI 页面",
                            "content": {"text/html": {"schema": {"type": "string"}}}
                        }
                    }
                }
            },
            "/openapi.json": {
                "get": {
                    "tags": ["docs"],
                    "summary": "OpenAPI 3.1.0 document",
                    "responses": {
                        "200": {
                            "description": "OpenAPI 文档",
                            "content": {"application/json": {"schema": {"type": "object"}}}
                        }
                    }
                }
            }
        },
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "sk-mf-... 虚拟 Key"
                },
                "xApiKey": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "x-api-key",
                    "description": "Anthropic 客户端兼容：`x-api-key: sk-mf-...`（`/v1/messages`；仍兼容 `Authorization: Bearer`）"
                },
                "xGoogApiKey": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "x-goog-api-key",
                    "description": "Gemini 客户端兼容：`x-goog-api-key: sk-mf-...` 或 `?key=`（`/v1beta/models/{model}:generateContent`；仍兼容 `Authorization: Bearer`）"
                }
            },
            "schemas": {
                "ChatCompletionRequest": {
                    "type": "object",
                    "required": ["model", "messages"],
                    "additionalProperties": true,
                    "properties": {
                        "model": {"type": "string", "description": "对外模型别名（快照 aliases.name）"},
                        "messages": {
                            "type": "array",
                            "items": {"$ref": "#/components/schemas/ChatMessage"}
                        },
                        "stream": {"type": "boolean", "default": false},
                        "max_tokens": {"type": "integer", "minimum": 1},
                        "temperature": {"type": "number"},
                        "top_p": {"type": "number"},
                        "tools": {"type": "array", "items": {"type": "object"}},
                        "tool_choice": {
                            "oneOf": [
                                {"type": "string"},
                                {"type": "object"}
                            ]
                        },
                        "stream_options": {
                            "type": "object",
                            "additionalProperties": true,
                            "properties": {
                                "include_usage": {"type": "boolean"}
                            }
                        }
                    }
                },
                "ChatMessage": {
                    "type": "object",
                    "required": ["role"],
                    "additionalProperties": true,
                    "properties": {
                        "role": {"type": "string", "examples": ["system", "user", "assistant", "tool"]},
                        "content": {
                            "oneOf": [
                                {"type": "string"},
                                {"type": "array", "items": {"type": "object"}}
                            ]
                        },
                        "name": {"type": "string"},
                        "tool_call_id": {"type": "string"}
                    }
                },
                "ChatCompletionResponse": {
                    "type": "object",
                    "additionalProperties": true,
                    "properties": {
                        "id": {"type": "string"},
                        "object": {"type": "string", "examples": ["chat.completion"]},
                        "created": {"type": "integer"},
                        "model": {"type": "string"},
                        "choices": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": true,
                                "properties": {
                                    "index": {"type": "integer"},
                                    "message": {
                                        "type": "object",
                                        "properties": {
                                            "role": {"type": "string"},
                                            "content": {"type": "string"}
                                        }
                                    },
                                    "finish_reason": {"type": ["string", "null"]}
                                }
                            }
                        },
                        "usage": {
                            "type": "object",
                            "additionalProperties": true,
                            "properties": {
                                "prompt_tokens": {"type": "integer"},
                                "completion_tokens": {"type": "integer"},
                                "total_tokens": {"type": "integer"}
                            }
                        }
                    }
                },
                "ResponsesRequest": {
                    "type": "object",
                    "required": ["model", "input"],
                    "additionalProperties": true,
                    "properties": {
                        "model": {"type": "string", "description": "对外模型别名"},
                        "instructions": {"type": "string", "description": "系统提示（映射为 IR system）"},
                        "input": {
                            "oneOf": [
                                {"type": "string"},
                                {"type": "array", "items": {"type": "object"}}
                            ],
                            "description": "输入：字符串或 Responses input item 数组（message/function_call/function_call_output 等）"
                        },
                        "max_output_tokens": {"type": "integer", "minimum": 1},
                        "temperature": {"type": "number"},
                        "top_p": {"type": "number"},
                        "stream": {"type": "boolean", "default": false},
                        "tools": {"type": "array", "items": {"type": "object"}},
                        "tool_choice": {},
                        "reasoning": {"type": "object", "properties": {"effort": {"type": "string"}}}
                    }
                },
                "ResponsesResponse": {
                    "type": "object",
                    "additionalProperties": true,
                    "properties": {
                        "id": {"type": "string"},
                        "object": {"type": "string", "examples": ["response"]},
                        "status": {"type": "string", "examples": ["completed", "incomplete"]},
                        "model": {"type": "string"},
                        "output": {"type": "array", "items": {"type": "object"}},
                        "output_text": {"type": "string"},
                        "usage": {
                            "type": "object",
                            "additionalProperties": true,
                            "properties": {
                                "input_tokens": {"type": "integer"},
                                "output_tokens": {"type": "integer"},
                                "total_tokens": {"type": "integer"}
                            }
                        }
                    }
                },
                "MessagesRequest": {
                    "type": "object",
                    "required": ["model", "messages"],
                    "additionalProperties": true,
                    "properties": {
                        "model": {"type": "string", "description": "对外模型别名"},
                        "system": {
                            "oneOf": [{"type": "string"}, {"type": "array", "items": {"type": "object"}}]
                        },
                        "messages": {"type": "array", "items": {"type": "object"}},
                        "max_tokens": {"type": "integer", "minimum": 1},
                        "temperature": {"type": "number"},
                        "top_p": {"type": "number"},
                        "stop_sequences": {"type": "array", "items": {"type": "string"}},
                        "stream": {"type": "boolean", "default": false},
                        "tools": {"type": "array", "items": {"type": "object"}},
                        "tool_choice": {"type": "object"},
                        "thinking": {
                            "type": "object",
                            "properties": {
                                "type": {"type": "string", "examples": ["enabled", "disabled"]},
                                "budget_tokens": {"type": "integer"}
                            }
                        }
                    }
                },
                "MessagesResponse": {
                    "type": "object",
                    "additionalProperties": true,
                    "properties": {
                        "id": {"type": "string"},
                        "type": {"type": "string", "examples": ["message"]},
                        "role": {"type": "string", "examples": ["assistant"]},
                        "model": {"type": "string"},
                        "content": {"type": "array", "items": {"type": "object"}},
                        "stop_reason": {"type": ["string", "null"]},
                        "stop_sequence": {"type": ["string", "null"]},
                        "usage": {
                            "type": "object",
                            "additionalProperties": true,
                            "properties": {
                                "input_tokens": {"type": "integer"},
                                "output_tokens": {"type": "integer"}
                            }
                        }
                    }
                },
                "ModelList": {
                    "type": "object",
                    "required": ["object", "data"],
                    "properties": {
                        "object": {"type": "string", "examples": ["list"]},
                        "data": {
                            "type": "array",
                            "items": {"$ref": "#/components/schemas/Model"}
                        }
                    }
                },
                "Model": {
                    "type": "object",
                    "required": ["id", "object", "owned_by"],
                    "properties": {
                        "id": {"type": "string"},
                        "object": {"type": "string", "examples": ["model"]},
                        "created": {"type": "integer"},
                        "owned_by": {"type": "string"},
                        "description": {"type": "string"},
                        "thinking_enabled": {"type": "boolean"},
                        "reasoning_effort": {"type": "string"},
                        "supported_entry_protocols": {
                            "type": "array",
                            "items": {"type": "string"},
                            "description": "模型对外支持的入口协议列表（来自 model_aliases.entry_protocols）"
                        },
                        "limit": {
                            "type": "object",
                            "required": ["context", "output"],
                            "properties": {
                                "context": {
                                    "type": ["integer", "null"],
                                    "description": "最大上下文 tokens（model_aliases.max_context_tokens）"
                                },
                                "output": {
                                    "type": ["integer", "null"],
                                    "description": "最大输出 tokens（model_aliases.max_output_tokens）"
                                }
                            }
                        },
                        "modalities": {
                            "type": "object",
                            "required": ["input", "output"],
                            "properties": {
                                "input": {
                                    "type": "array",
                                    "items": {"type": "string", "enum": ["text", "image", "audio", "video"]},
                                    "description": "支持的输入模态列表"
                                },
                                "output": {
                                    "type": "array",
                                    "items": {"type": "string", "enum": ["text", "image", "audio", "video"]},
                                    "description": "支持的输出模态列表"
                                }
                            }
                        }
                    }
                },
                "ErrorResponse": {
                    "type": "object",
                    "required": ["error"],
                    "properties": {
                        "error": {
                            "type": "object",
                            "required": ["message", "type", "code"],
                            "properties": {
                                "message": {"type": "string"},
                                "type": {"type": "string"},
                                "param": {"type": ["string", "null"]},
                                "code": {"type": "string"}
                            }
                        }
                    },
                    "example": {
                        "error": {
                            "message": "Incorrect API key provided.",
                            "type": "invalid_request_error",
                            "param": null,
                            "code": "invalid_api_key"
                        }
                    }
                },
                "HealthResponse": {
                    "type": "object",
                    "required": ["status"],
                    "properties": {"status": {"type": "string"}}
                }
            },
            "headers": {
                "TraceId": {
                    "description": "请求追踪 ID（所有错误响应均返回；成功响应也返回）",
                    "schema": {"type": "string"}
                },
                "RequestId": {
                    "description": "上游 request id；错误响应无上游 ID 时可用 trace id 兜底",
                    "schema": {"type": "string"}
                }
            },
            "responses": {
                "BadRequest": error_response("请求参数/请求体错误（400）", "invalid_request_error"),
                "Unauthorized": error_response("无效或缺失 API Key（401 invalid_api_key）", "invalid_api_key"),
                "PaymentRequired": error_response("租户余额不足（402 quota_exhausted）", "quota_exhausted"),
                "Forbidden": error_response("Key 状态/审批/模型白名单/租户限制（403）", "model_not_allowed"),
                "RateLimited": error_response("RPM/TPM 超限（429 rate_limit_exceeded）", "rate_limit_exceeded"),
                "InternalError": error_response("内部错误（500 internal_error）", "internal_error"),
                "BadGateway": error_response("上游失败（502 upstream_error）", "upstream_error"),
                "ServiceUnavailable": error_response("无快照/无可用渠道/计费后端不可用/并发队列超时（503）", "billing_unavailable"),
                "NotFound": error_response("模型或端点不存在（404 model_not_found）", "model_not_found")
            }
        }
    })
}

fn error_response(description: &str, example_code: &str) -> Value {
    json!({
        "description": description,
        "headers": {
            "x-trace-id": {"$ref": "#/components/headers/TraceId"},
            "x-request-id": {"$ref": "#/components/headers/RequestId"}
        },
        "content": {
            "application/json": {
                "schema": {"$ref": "#/components/schemas/ErrorResponse"},
                "example": {
                    "error": {
                        "message": description,
                        "type": if example_code == "quota_exhausted" {
                            "insufficient_quota"
                        } else {
                            "invalid_request_error"
                        },
                        "param": null,
                        "code": example_code
                    }
                }
            }
        }
    })
}
