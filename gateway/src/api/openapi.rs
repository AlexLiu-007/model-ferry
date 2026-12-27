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
            {"name": "chat", "description": "OpenAI Chat Completions 兼容接口"},
            {"name": "models", "description": "模型列表"},
            {"name": "health", "description": "健康检查"},
            {"name": "metrics", "description": "Prometheus 指标"},
            {"name": "docs", "description": "API 文档"}
        ],
        "paths": {
            "/v1/chat/completions": {
                "post": {
                    "tags": ["chat"],
                    "summary": "Chat Completions",
                    "description": "OpenAI Chat Completions 兼容入口。`stream=true` 时返回 `text/event-stream`（SSE 逐块透传，并自动注入 `stream_options.include_usage=true` 若未显式设置）。鉴权：`Authorization: Bearer sk-mf-...`。",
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
                        "403": {"$ref": "#/components/responses/Forbidden"},
                        "429": {"$ref": "#/components/responses/RateLimited"},
                        "500": {"$ref": "#/components/responses/InternalError"},
                        "502": {"$ref": "#/components/responses/BadGateway"},
                        "503": {"$ref": "#/components/responses/ServiceUnavailable"}
                    }
                }
            },
            "/v1/models": {
                "get": {
                    "tags": ["models"],
                    "summary": "List Models",
                    "description": "返回当前 API Key 可访问的 active 已上架模型列表（按 `allowed_models` 过滤；空数组拒绝所有模型）。",
                    "security": [{"bearerAuth": []}],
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
                                            "reasoning_effort": "high"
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
                    "responses": {
                        "200": {
                            "description": "Prometheus 文本格式指标（请求/错误/TTFT/duration/inflight/queue/tokens）",
                            "content": {
                                "text/plain": {
                                    "schema": {"type": "string"},
                                    "example": "# TYPE mf_gateway_inflight gauge\nmf_gateway_inflight 0\n"
                                }
                            }
                        }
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
                        "reasoning_effort": {"type": "string"}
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
            "responses": {
                "BadRequest": error_response("请求参数/请求体错误（400）", "invalid_request_error"),
                "Unauthorized": error_response("无效或缺失 API Key（401 invalid_api_key）", "invalid_api_key"),
                "Forbidden": error_response("Key 状态/审批/模型白名单/租户限制（403）", "model_not_allowed"),
                "RateLimited": error_response("RPM/TPM 超限或余额不足（429，rate_limit_exceeded / quota_exhausted）", "rate_limit_exceeded"),
                "InternalError": error_response("内部错误（500 internal_error）", "internal_error"),
                "BadGateway": error_response("上游失败（502 upstream_error）", "upstream_error"),
                "ServiceUnavailable": error_response("无快照/无可用渠道/计费后端不可用（503）", "billing_unavailable")
            }
        }
    })
}

fn error_response(description: &str, example_code: &str) -> Value {
    json!({
        "description": description,
        "content": {
            "application/json": {
                "schema": {"$ref": "#/components/schemas/ErrorResponse"},
                "example": {
                    "error": {
                        "message": description,
                        "type": "invalid_request_error",
                        "param": null,
                        "code": example_code
                    }
                }
            }
        }
    })
}
