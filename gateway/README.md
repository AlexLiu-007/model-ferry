# mf-gateway

ModelFerry 数据面网关：OpenAI Chat / OpenAI Responses / Anthropic Messages / Gemini generateContent 四入口 + 多协议上游（`openai_chat` / `openai_responses` / `anthropic_messages` / `gemini_generate_content`，同协议透传或经 `mf-proto` IR 翻译）+ 虚拟 Key 鉴权/限流 + 路由 fallback + usage/性能采集 + 按上游协议模板 `mf-billing` 定价 + Redis 热账本 + 计费事件 + 快照热加载。REQ-037 核心能力之上，REQ-041 增加多协议入口与协议转换；Gemini 原生协议支持 AI Studio 与 Vertex AI 渠道端点。

## 目录结构与模块职责

```text
gateway/src/
├── main.rs                      # 唯一二进制入口：日志/配置/AppState 初始化/启动/优雅停机
├── lib.rs                       # crate 根：模块声明 + `pub use app::build_app`
├── app.rs                       # 对外 HTTP 入口：`build_app(state)` 路由装配
├── api/
│   ├── mod.rs
│   ├── error.rs                 # ApiError（按入口协议格式输出：OpenAI `{error:{...}}` / Anthropic `{type:"error",error:{...}}`；同协议透传错误体原样输出）
│   ├── openapi.rs               # OpenAPI 3.1.0 文档构建（serde_json 手写）
│   └── routes/
│       ├── mod.rs
│       ├── health.rs            # GET /healthz /livez /readyz
│       ├── metrics.rs           # GET /metrics（Prometheus 文本）
│       ├── models.rs            # GET /v1/models（含 supported_entry_protocols）
│       ├── chat_completions.rs  # POST /v1/chat/completions（OpenAI Chat 入口）
│       ├── responses.rs         # POST /v1/responses（OpenAI Responses 入口）
│       ├── messages.rs          # POST /v1/messages（Anthropic Messages 入口）
│       ├── gemini.rs            # POST /v1beta/models/{model}:generateContent|streamGenerateContent（Gemini 原生入口）
│       └── docs.rs              # GET /docs /openapi.json /（302 → /docs）
├── auth/mod.rs                  # 虚拟 Key 鉴权矩阵（Bearer + Anthropic x-api-key + Gemini x-goog-api-key 兼容；status/审批/过期/租户/用户/白名单）
├── billing/mod.rs               # mf_billing::price 集成（预留估算/结算 Charge/零 charge）
├── config/mod.rs                # GatewayConfig（env 解析与默认值）
├── infra/
│   ├── mod.rs
│   ├── crypto.rs                # 渠道密钥 AES-256-GCM `v1:` 解密
│   └── redis.rs                 # Redis 连接管理（惰性连接/失败快速返回/pubsub）
├── ledger/mod.rs                # Redis 热账本 Lua reserve/commit/refund + 代际 + PG 冷启动
├── observability/
│   ├── mod.rs
│   ├── metrics.rs               # Prometheus 计数器/直方图/渲染
│   └── event.rs                 # usage 事件 XADD `mf-usage:stream` 与 spool
├── pipeline/
│   ├── mod.rs                   # 公开 chat_completions/responses/messages/gemini_generate_content/models_response/estimate_tpm_tokens + 共享工具
│   ├── chat.rs                  # 四入口共用主流程：IR 解析→鉴权→限流→预留→路由（透传/翻译）→定价→结算→事件
│   ├── stream.rs                # 流式 SSE 任务：逐事件翻译或逐 chunk 透传/取消上游/原始 usage/结算/事件
│   ├── telemetry.rs             # AttemptRecord/EventFields/perf 裁剪/事实与 token 统计
│   ├── guards.rs                # InFlightGuard / ReservationGuard（Drop 异步退款）
│   └── models.rs                # /v1/models 响应、estimate_tpm_tokens
├── routing/
│   ├── mod.rs                   # 路由选择（priority/权重/渠道与密钥过滤/协议变换推导/缓存解密/上游头）
│   └── ratelimit.rs             # RPM/TPM Redis Lua 滑动窗口限流
├── snapshot/
│   ├── mod.rs                   # 模块重导出（保持 `gateway::snapshot::SnapshotPayload` 等路径）
│   ├── dto.rs                   # SnapshotPayload 与 DTO（与 mf-admin 快照端点对齐）
│   ├── compile.rs               # compile_snapshot：校验并编译价格表（books_by_protocol 多协议）/路由/渠道/密钥/FX/节假日
│   └── client.rs                # fetch_snapshot（条件请求/304）与 send_heartbeat
├── state/mod.rs                 # AppState：快照 RwLock、HTTP client、Redis、PG、指标、密钥缓存
└── upstream/
    ├── mod.rs                   # 重导出
    ├── request.rs               # 请求体透传重写（按协议）、prompt 估算、非流式响应提取
    ├── sse.rs                   # SseParser/StreamAggregate（四协议 IR 事件汇总）/按协议 resolve_usage
    └── error.rs                 # 上游错误摘要截断（≤2KB）与脱敏
```

协议转换/任意入口×上游适配器位于纯库 `crates/mf-proto`（IR + 四入口/四上游适配器；详见 `crates/mf-proto/README.md`），网关仅负责 HTTP/管线/计费/账本/事件。

**入口链**：`main.rs`（读取 env → `AppState::new` → 拉取快照 → 启动后台刷新/心跳 → `build_app(state)` → `axum::serve` + 优雅停机）→ `app.rs::build_app`（装配 `/docs`、`/openapi.json`、`/`、健康/指标、`/v1/models`、`/v1/chat/completions`、`/v1/responses`、`/v1/messages`、`/v1beta/models/{model}:generateContent`）→ `api/routes/*` 处理器（薄封装）→ `pipeline`（`chat.rs`/`stream.rs`/`models.rs`/`telemetry.rs`/`guards.rs`）→ `auth`/`routing`/`upstream`/`billing`/`ledger`/`observability`/`snapshot` + `mf-proto`（入口/上游适配器与 IR）。`lib.rs` 只做模块声明与 `pub use app::build_app`。

## 运行

```bash
cargo run -p gateway --bin mf-gateway
```

### 环境变量

| 变量 | 默认 | 说明 |
|---|---|---|
| `GATEWAY_BIND_ADDR` | `0.0.0.0:8090` | HTTP 监听地址 |
| `DATABASE_URL` | 空 | PostgreSQL；仅用于钱包热键缺失时的 `wallets` 冷启动（strict 模式必需） |
| `REDIS_URL` | `redis://127.0.0.1:6379/0` | Redis（限流/热账本/事件/配置 pub/sub） |
| `CHANNEL_SECRET_KEY` | 必填 | 与 `mf-admin` 共享的渠道密钥加密 key（base64 32 字节 / 64 位 hex / 32 字节原串） |
| `GATEWAY_INTERNAL_URL` | 空 | `mf-admin` 基地址（快照/心跳） |
| `GATEWAY_INTERNAL_TOKEN` | 空 | 内部接口 `X-Gateway-Token` |
| `GATEWAY_NODE_ID` | `<hostname>-<pid>` | 节点标识（事件 `gateway_node`/心跳） |
| `GATEWAY_MAX_ATTEMPTS` | `3` | 单请求最多上游尝试次数（含 fallback） |
| `GATEWAY_STRICT_MODE` | `true` | `true` 余额不足拒绝、Redis 不可用 fail-closed；`false` 为 soft（仅预检、Redis 故障放行并靠 spool 记录） |
| `GATEWAY_SPOOL_DIR` | `./gateway-spool` | 事件 XADD 失败时的 spool 目录（`{request_id}.json`，先写临时文件再原子 rename） |
| `GATEWAY_USAGE_STREAM_MAXLEN` | `0` | usage stream 可选裁剪上限；默认 0 不裁剪，避免运行时删除尚未消费/pending 事件 |
| `GATEWAY_SNAPSHOT_POLL_SECONDS` | `10` | 快照轮询兜底间隔（另有 `mf-cfg:rev` pub/sub 触发） |
| `GATEWAY_HEARTBEAT_SECONDS` | `15` | 节点心跳间隔（失败忽略） |
| `GATEWAY_RESERVE_TTL_SECONDS` | `900` | `mf-rsv:{request_id}` 预留 TTL |
| `GATEWAY_HOT_KEY_TTL_SECONDS` | `300` | `mf-bal`/`mf-frozen` 热键 TTL（默认覆盖上游超时 120s + 余量；每次预留/结算/退款刷新；缺失时从 PG 冷启动） |
| `GATEWAY_UPSTREAM_TIMEOUT_SECONDS` | `120` | 上游发送/非流式读取超时 |
| `GATEWAY_UPSTREAM_CONNECT_TIMEOUT_SECONDS` | `5` | 上游连接超时 |
| `GATEWAY_TRUSTED_PROXIES` / `TRUSTED_PROXIES` | 空 | 可信反向代理 IPv4/IPv6 地址或 CIDR（`GATEWAY_TRUSTED_PROXIES` 优先，回退 `TRUSTED_PROXIES`）；仅当 TCP peer 命中时才采信 `X-Forwarded-For`/`X-Real-IP` 写入请求 `client_ip`，默认仅记录 TCP peer |
| `GATEWAY_METRICS_TOKEN` | 空 | 设置后 `/metrics` 需 `Authorization: Bearer <token>` 或 `X-Metrics-Token: <token>`；未设置保持匿名兼容 |
| `GATEWAY_STREAM_IDLE_TIMEOUT_SECONDS` | `60` | 流式上游 idle 超时（秒）；`0` 关闭。超时取消上游、释放/结算预留并记 `error_class=stream_idle_timeout` |
| `GATEWAY_STREAM_MAX_DURATION_SECONDS` | `1800` | 单条流式总时长上限（秒）；`0` 关闭。超时记 `error_class=stream_max_duration` |
| `GATEWAY_REDIS_TIMEOUT_MS` | `2000` | 请求路径 Redis 命令超时（限流 Lua/账本 reserve·commit·refund/XADD）；`0` 关闭；超时按 Redis 错误 invalidate 并遵循 strict/soft 语义 |
| `GATEWAY_MAX_CONCURRENT_REQUESTS` | `256` | 并发准入上限；`0` 不限制。流式任务持有 permit 到流结束 |
| `GATEWAY_QUEUE_TIMEOUT_MS` | `5000` | 并发准入排队等待上限；超时返回入口协议 503 `server_busy` + `Retry-After` |
| `GATEWAY_CHANNEL_COOLDOWN_SECONDS` | `30` | 渠道/Key 连续失败 3 次后的进程内冷却时长（秒）；`0` 关闭。上游 `Retry-After` 可覆盖本次冷却（裁剪 1..3600） |
| `LOG_LEVEL` | `info` | tracing 过滤级别（复用 `mf-obs`） |

## 端点

| 方法 | 路径 | 说明 |
|---|---|---|
| `POST` | `/v1/chat/completions` | OpenAI Chat 入口（`stream` true/false；同协议透传或跨协议翻译） |
| `POST` | `/v1/responses` | OpenAI Responses 入口（`input`/`instructions`/`max_output_tokens`/`reasoning`；`stream` true/false） |
| `POST` | `/v1/messages` | Anthropic Messages 入口（`x-api-key` 或 Bearer；`system`/`messages`/`max_tokens`/`stop_sequences`/`thinking`；`stream` true/false） |
| `POST` | `/v1beta/models/{model}:generateContent` / `:streamGenerateContent` | Gemini generateContent 原生入口（模型名在 URL 路径；`x-goog-api-key` / `?key=` 或 Bearer；`contents`/`systemInstruction`/`tools`/`toolConfig`/`generationConfig`；流式 `?alt=sse` 或省略保持 SSE，其他 `alt` 返回 Gemini 格式 400） |
| `GET` | `/v1/models` | 当前 Key 可访问的 active 已上架模型（`allowed_models` 过滤；空数组拒绝所有模型；OpenAI 官方 `id/object/created/owned_by` 结构，附加 `description`/`thinking_enabled`/`reasoning_effort`/`supported_entry_protocols`、`limit:{context,output}`（上下文/输出上限）与 `modalities:{input,output}`（输入/输出模态数组））；鉴权兼容 Bearer、`x-api-key`、`x-goog-api-key`、`?key=` |
| `GET` | `/v1/models/{model}` | OpenAI 单模型对象；同样按 `allowed_models` + active/listed 过滤，不可见返回 404 |
| `POST` | `/v1/messages/count_tokens` | Anthropic `count_tokens`（x-api-key/Bearer + 模型白名单）；返回 `{input_tokens}`，使用网关字符/媒体启发式**近似估算**，不等同官方 tokenizer |
| `GET` | `/v1beta/models` / `/v1beta/models/{model}` | Gemini 模型列表/单模型（`{models:[{name:"models/<alias>",displayName,...}]}` 基础字段）；鉴权兼容 `x-goog-api-key`/Bearer/`?key=`，同样按 `allowed_models` + active/listed 过滤 |
| `GET` | `/healthz` / `/livez` | 进程存活（200） |
| `GET` | `/readyz` | 已加载快照 → 200；无快照 → 503（fail-closed） |
| `GET` | `/metrics` | Prometheus 文本（`mf_gateway_requests_total`/`errors_total`/`ttft_ms`/`duration_ms`/`upstream_ttft_ms`/`queue_ms`/`inflight`/`queue_depth`/`tokens_total`/`charge_flags_total`）；可选 `GATEWAY_METRICS_TOKEN` 鉴权，标签 map 有 256 序列硬上限并折叠到 `other` |
| `GET` | `/docs` | Swagger UI 页面（FastAPI 风格；`text/html; charset=utf-8`；不鉴权、不访问快照） |
| `GET` | `/openapi.json` | OpenAPI 3.1.0 文档 JSON（不鉴权、不访问快照） |
| `GET` | `/` | 302 重定向到 `/docs` |

所有响应统一注入安全响应头：`x-content-type-options: nosniff`、`x-frame-options: DENY`、`referrer-policy: no-referrer`、`permissions-policy: camera=(), microphone=(), geolocation=()`；`/v1/*` 响应默认 `cache-control: no-store`（处理器已设置 `Cache-Control` 时不覆盖，`/docs` 与 `/openapi.json` 保持各自缓存策略）。

> 本地默认监听 `GATEWAY_BIND_ADDR`（默认 `0.0.0.0:8090`，文档地址 `http://127.0.0.1:8090/docs`）；如端口被占用可通过 `GATEWAY_BIND_ADDR` 覆盖。

### API 文档（Swagger UI / OpenAPI）

- `GET /docs`：200 `text/html; charset=utf-8`，通过 CDN 引入 `swagger-ui-dist@5` CSS/JS，`SwaggerUIBundle({ url: '/openapi.json', dom_id: '#swagger-ui', deepLinking: true, persistAuthorization: true, ... })`，页面标题 `ModelFerry Gateway Docs`，风格干净类似 FastAPI（隐藏默认 topbar、精简页脚）。
- `GET /openapi.json`：OpenAPI `3.1.0` JSON；`info.title = "ModelFerry Gateway API"`、`info.version = CARGO_PKG_VERSION`、`servers: [{"url": "/"}]`、tags；paths 覆盖 `POST /v1/chat/completions`（Bearer；ChatCompletionRequest schema 含 `model`/`messages` 必填及 `stream`/`max_tokens`/`temperature`/`top_p`/`tools`/`tool_choice`/`stream_options.include_usage`，`additionalProperties: true`；200 同时声明 `application/json` 与 `text/event-stream`；400/401/403/429/500/502/503 引用 ErrorResponse）、`POST /v1/responses`（ResponsesRequest/ResponsesResponse 概要，Bearer）、`POST /v1/messages`（MessagesRequest/MessagesResponse 概要，`xApiKey`/`bearerAuth` 双安全方案）、`POST /v1beta/models/{model}:generateContent`（Gemini 原生入口概要，`xGoogApiKey`/`bearerAuth` 双安全方案）、`GET /v1/models`（Model 含 `supported_entry_protocols`）、`/healthz`、`/livez`、`/readyz`（200/503）、`/metrics`（`text/plain`）以及 `/docs`、`/openapi.json`；`components.securitySchemes` 含 `bearerAuth`（`type: http`, `scheme: bearer`）、`xApiKey`（`type: apiKey`, `in: header`, `name: x-api-key`）与 `xGoogApiKey`（`type: apiKey`, `in: header`, `name: x-goog-api-key`）；包含 `ChatCompletionRequest`/`ChatCompletionResponse`/`ResponsesRequest`/`ResponsesResponse`/`MessagesRequest`/`MessagesResponse`/`ModelList`/`Model`/`ErrorResponse`/`HealthResponse` 等 schema 与 request/response 示例。
- `GET /`：302 `Location: /docs`。
- 文档端点不鉴权、不访问快照；无快照时 `/docs`、`/openapi.json` 仍返回 200（`/readyz` 仍 503、业务仍 fail-closed）。

### 鉴权与错误体

- OpenAI 入口（`/v1/chat/completions`、`/v1/responses`、`/v1/models`）：`Authorization: Bearer sk-mf-...`。
- Anthropic 入口（`/v1/messages`）：优先 `x-api-key: sk-mf-...`（可附带 `anthropic-version`），兼容 `Authorization: Bearer sk-mf-...`。
- Gemini 入口（`/v1beta/models/{model}:generateContent`）：优先 `x-goog-api-key: sk-mf-...` 或 `?key=sk-mf-...`，兼容 `Authorization: Bearer sk-mf-...`。
- 按快照 `virtual_keys.key_hash`（SHA-256，hex/base64 兼容）查找。校验顺序：格式 → 哈希（401 `invalid_api_key`）→ `status=active`（403 `key_disabled`）→ `approval_status`（`key_pending_approval`/`key_rejected`）→ `expires_at`（`key_expired`）→ 租户 active（`tenant_disabled`）→ 创建者/分配用户 active（`user_disabled`）→ `allowed_models` 空或不含请求 model（403 `model_not_allowed`，大小写不敏感）→ 模型 `entry_protocols` 包含本次入口协议（否则 403 `protocol_not_enabled`）。
- 所有响应（含 400/401/402/403/404/429/501/503、Gemini 路由早退、`/v1/models` 鉴权失败）均返回 `x-trace-id`（合法请求头回显，否则生成 UUID）；错误响应缺少 `x-request-id` 时用 trace id 兜底，上游有 `x-request-id`/`request-id` 时返回上游 ID。OpenAPI 在错误响应中声明该响应头。
- 错误体按入口协议输出：OpenAI 入口 `{"error":{"message","type","param","code"}}`；Anthropic 入口 `{"type":"error","error":{"type","message"}}`（错误 type 按状态映射：400 `invalid_request_error` / 401 `authentication_error` / 403 `permission_error` / 404 `not_found_error` / 429 `rate_limit_error` / 5xx `api_error`）；Gemini 入口 `{"error":{"code","message","status"}}`（400 `INVALID_ARGUMENT` / 401 `UNAUTHENTICATED` / 402/429 `RESOURCE_EXHAUSTED` / 403 `PERMISSION_DENIED` / 404 `NOT_FOUND` / 501 `UNIMPLEMENTED` / 503 `UNAVAILABLE` / 5xx `INTERNAL`）。同协议透传的上游错误体原样输出；跨协议翻译路径的上游错误映射为入口协议格式并脱敏凭据。

### 限流

- 两级限额：租户/模型规则级总闸与 `virtual_keys.rpm_limit/tpm_limit`（单个 Key 子闸），任一维度超限即拒绝，其他维度不部分扣减。解析顺序：快照 `tenant_rate_limits` 中精确 `tenant_id + alias_id` 的模型规则 → 同租户 `alias_id` 为空的租户级规则 → 平台默认配置（`settings.platform_rate_limit_enabled` 开启时使用 `platform_default_rpm_limit` 默认 100 / `platform_default_tpm_limit` 默认 1000000，关闭时不限流）。模型规则只约束该租户+模型，同租户其他未配置模型走平台默认配置；规则命中后整组采用规则值（空维度不限）。
- 单次 Redis Lua 原子检查选中的租户/模型桶与 Key 的 RPM/TPM 四桶，使用 60 个一秒时间片 Hash 桶（租户/平台桶 `mf-rl:{tenant_id}:tenant:{rpm|tpm}`、模型桶 `mf-rl:{tenant_id}:model:{alias_id}:{rpm|tpm}`、Key 桶 `mf-rl:{tenant_id}:key:{key_id}:{rpm|tpm}`），成本与 QPS/限额无关；TTL 120s。
- TPM 按估算 `prompt + max_tokens` 计；缺省 max_tokens 取候选路由涉及的上游协议默认值的最大值（Anthropic 32000，其余 1024）；超限返回 429 `rate_limit_exceeded`，`Retry-After` 按最早时间片失效动态计算，并带 `X-MF-RateLimit-Scope: tenant|tenant_model|key`、`X-MF-RateLimit-Dimension: rpm|tpm`；strict 模式 Redis 不可用或命令超时返回 503 `billing_unavailable`。

### 路由与转发

- 模型别名必须 `status=active` 且有生效版本路由（快照已按 active 版本筛选），否则 404 `model_not_found`。
- 路由按 `priority` 升序；同优先级按 `weight` 加权随机无放回；过滤停用渠道/不可用渠道密钥（`status=active`、`weight>0`、未过期）；无可用目标 503 `no_available_channel`。
- 变换方式由入口协议与路由 `protocols` 自动推导（REQ-052/REQ-041/REQ-059，快照/配置不再有 `transform`）：入口协议 ∈ 路由 `protocols` → `Passthrough`（即使配置了 `normalize_targets` 仍透传）；否则若 `normalize_targets[入口协议]` 显式配置且目标协议 ∈ 路由 `protocols` 且已实现，**始终使用该配置目标**生成 `Canonical { upstream_protocol }`，不再因 `check_request` 失败静默回退到其他协议；目标协议不支持的可选字段在 canonical 转换时按白名单丢弃、输出 WARN 日志并在事件 `perf.dropped_fields` 记录（不阻断请求，失败事件 `protocol` 仍记录配置目标协议）；未配置目标时按路由 `protocols` 顺序遍历已实现上游协议（`IMPLEMENTED_UPSTREAM_PROTOCOLS = ["openai_chat","openai_responses","anthropic_messages","gemini_generate_content"]`），选首个通过能力校验 `check_request(ir, entry, upstream)` 的协议（全部不满足保留首个已实现协议作为回退；无任何已实现协议时跳过该路由）。预留/定价协议（`reserve_protocol_for`）直接取首条候选路由的 `upstream_protocol`，与 canonical 转换实际使用协议一致。
- canonical 转换采用参考项目 CLIProxyAPI 的白名单策略（仅入口 != 上游时生效）：`mf-proto::upstream::build_request_with_report` 丢弃目标协议不支持的字段并返回 `dropped_fields`，网关记录 `tracing::warn!(..., dropped_fields = ?...)` 并写入事件 `perf.dropped_fields`，不阻断请求。覆盖 IR `extra` 未知顶层字段（如 Chat `seed`、Anthropic `container`、Responses `truncation`/`previous_response_id`）、`stop` × Responses 或不支持 stop 的 Chat 模型、`top_k` × OpenAI、`metadata` × Chat 未开启 store / Responses `store=false`、`store` × Anthropic、Anthropic 不支持的 `service_tier` / `response_format=json_object` / 强制 `tool_choice` 冲突（丢弃 `tool_choice`）、`unsupported_tools`（如 Responses hosted `web_search`/`tool_search`）等；入口解析阶段的结构/媒体错误仍显式报错。能力矩阵 `check_request` 仍用于未配置归一化目标时的路由能力选择。Responses `store` 解析并保留到 IR 的 `store`：OpenAI 上游透传布尔值，带 `metadata` 时若未显式关闭则 Responses 上游下发 `store=true`，显式 `store=false` 时丢弃 `metadata` 并记录 `metadata`；OpenAI Chat 仅在 `store=true` 时携带 `metadata`（未开启存储时丢弃 metadata 并记录，避免上游 400 且不静默改变存储策略）；Anthropic 上游保留 `metadata`、忽略 `store` 并记录 `store`。Responses `include`/`text.verbosity` 作为无状态兼容提示做语法校验后忽略（Codex CLI 常用，透传路径仍原样保留）。模型 `entry_protocols` 不包含入口协议 → 403 `protocol_not_enabled`。
- 无任何可用路由返回 501 `protocol_not_supported`。历史快照中多余的 `transform`/`capabilities` 字段按 serde 默认忽略。
- 上游 URL：`effective_base = protocol_base_urls[upstream_protocol] ?? base_url`，`trim_end_matches('/') + "/" + suffix`（不自动补 `/v1`）：`openai_chat` → `chat/completions`、`openai_responses` → `responses`、`anthropic_messages` → `v1/messages`。上游为 `anthropic_messages` 且渠道头未提供时补充 `anthropic-version: 2023-06-01`。Gemini 上游端点按渠道 Base URL 自动适配：AI Studio（`generativelanguage.googleapis.com` 或自定义前缀）→ `v1beta/models/{model}:generateContent`（流式 `:streamGenerateContent?alt=sse`，base 已带 `/v1beta` 时去重）；Vertex AI（主机 `*-aiplatform.googleapis.com`/`aiplatform.googleapis.com` 或 base 路径含 `/projects/`、`/publishers/google/models`）→ `publishers/google/models/{model}:generateContent`（流式 `:streamGenerateContent?alt=sse`），支持 base 到 `.../v1/projects/{project}/locations/{location}`、仅到 `.../v1/projects/{project}`（由区域主机名推导 location）或到 `.../publishers/google/models`；Vertex 认证支持 `bearer`（手工 OAuth2 访问令牌）、`api_key_header`（Express API Key）与 `service_account`（推荐：渠道密钥保存完整 Service Account JSON 或 PEM 私钥，网关用 `jsonwebtoken` 签发 RS256 JWT 断言 `iss=client_email/scope/aud=token_uri/iat/exp(+3600s)`，POST `token_uri` 以 `grant_type=urn:ietf:params:oauth:grant-type:jwt-bearer` 换取 access token，按渠道密钥 id+密文+Service Account 配置在进程内缓存至过期前 60 秒并自动刷新；`auth_config.service_account_email`/`service_account_token_uri`/`service_account_scope` 可覆盖 JSON 内配置，默认 token URI `https://oauth2.googleapis.com/token`、默认 scope `https://www.googleapis.com/auth/cloud-platform`；换取失败记入尝试错误并尝试下一候选，不泄漏私钥或断言）。Vertex 主机缺少 project/location 前缀时返回明确错误。
- 认证头按渠道 `auth_type`（`bearer`/`api_key_header`/`service_account`/`none`）、`auth_header_name`、`auth_value_prefix` 与 `extra_headers` 生成；`secret_ciphertext` 以 `CHANNEL_SECRET_KEY` 做 AES-256-GCM `v1:` 解密（按 key id+密文内存缓存，容量上限 1024、满时清空轮换，不落日志/事件）。
- 请求体：
  - Passthrough（入口 == 上游）：仅重写 `model=upstream_model`，保留未知字段；`openai_chat` 流式未显式设置 `stream_options.include_usage` 时注入 `true`；`gemini_generate_content` 移除请求体 `model`/`stream`（模型与流式由 URL 路径决定），其余字段原样转发。
  - Canonical（入口 != 上游）：`mf-proto` 入口解析 → IR → 上游适配器 `build_request_with_report` 按目标协议白名单构造请求（system/`max_tokens`/stop/tools/tool_choice/思考参数按协议映射；不支持字段丢弃并写入 `dropped_fields`、WARN 日志与事件 `perf.dropped_fields`）；思考参数按模型 `thinking_enabled`/`reasoning_efforts` 与 ADR-008 §2.2.2 处理：入口请求 effort/thinking 按固定映射归一（minimal/low→low、medium/high/xhigh→high、max/ultra→max；Anthropic 入口 budget ≤1024→low、≤4096→high、>4096→max），缺省目标档 `high`，模型集合回退 ≤ 目标档最高档/最低档；最终选中的档位原样下发（`low/medium/high/xhigh/max` → Chat/Responses 对应 `reasoning_effort`/`reasoning.effort`，Anthropic 上游预算 1024/2048/4096/8192/16384，不再把 medium/xhigh 二次折叠为 high）；`thinking_enabled=false` 或客户端禁用时不下发；Anthropic 上游请求保证 `thinking.budget_tokens < max_tokens`（显式 `max_tokens <= 1024` 时省略 thinking，`max_tokens > 1024` 且预算过大时钳制预算为 `max_tokens - 1`，未显式 `max_tokens` 时默认 32000，预算 + 1024 更大时取后者；网关预留估算调用 `mf_proto::upstream::default_max_tokens_for_protocol` 对齐；thinking 启用时丢弃 temperature、超出 `[0.95,1.0]` 的 top_p 与 top_k，强制 tool_choice 冲突时丢弃 tool_choice，均记录 `dropped_fields`）；`openai_chat` 流式请求由 `mf-proto` 注入 `stream_options.include_usage=true`（与透传一致，原始 usage 不丢失）；未知顶层字段仅在 canonical 转换时丢弃并记录 `dropped_fields`。
- Responses 入口支持 Codex CLI 的 `tools[].type=namespace`（function/custom 成员投影为 `<namespace>__<member>` 并保留响应还原映射）、`tools[].type=custom`、`input[].type=additional_tools` 及 `custom_tool_call`/`custom_tool_call_output` 历史；`web_search`/`tool_search` 等 hosted 工具在 passthrough 原样保留，在 canonical 转换时丢弃并记录 `dropped_fields`（如 `tools[].type=web_search`）。
- 透传与严格 IR 解析解耦：同协议 passthrough 只要求 JSON 对象、合法 `model`、鉴权/路由/限流/预留等网关职责，**不要求请求能解析进 IR**；遇到未来新增的工具类型、输入项类型或未知字段时，入口解析失败不会阻断 passthrough（仅重写 `model`，Chat 流式按需注入 `stream_options.include_usage=true`，其余字段原样转发），上游自行校验，**passthrough 不执行任何字段丢弃/转换逻辑**；仅当所有候选路由都是 canonical 翻译时，入口解析阶段无法识别的结构才返回入口协议对应的严格解析错误，而已进入 IR 的顶层未知字段/目标协议不支持参数在 canonical 构建阶段按白名单丢弃并记录 `dropped_fields`。prompt/max_tokens 估算在无 IR 时回退到原始请求体（支持 `messages`/`input`/`instructions`/`system` 与 `max_tokens`/`max_completion_tokens`/`max_output_tokens`）。
- 响应：Passthrough 原样透传上游响应/SSE；Canonical 用 `mf-proto` 将上游响应/SSE 逐事件转换为入口协议格式（不整包缓冲）；流式终止帧（usage/结束标记）在编码器 `finish()` 输出，保证晚到 usage 完整带入。工具结果媒体跨协议保留（Anthropic/Responses 原生，Chat 中继为后续 user 消息）；Anthropic 上游历史修复 tool_use/tool_result 配对；思考 signature/redacted 通过 Responses reasoning `encrypted_content` 载体往返；Anthropic 缺省 `max_tokens=32000` 且预留估算按上游协议默认值对齐；Responses 入口流式错误闭合部分 item 后输出 `error` + `response.failed`。
- fallback：连接错误/超时/上游 429/5xx 尝试下一候选，最多 `GATEWAY_MAX_ATTEMPTS` 次；同渠道失败后优先轮换该渠道其他可用 Key，仍失败再进入下一个候选渠道；上游 4xx（除 429）不 fallback；全部失败返回最后上游状态（连接类错误 502）并按入口协议输出错误。解析上游 `Retry-After`（秒或 HTTP 日期，裁剪 1..=3600）用于冷却与返回给客户端（未提供时 429 默认 60）。进程内渠道/Key 连续失败 3 次进入冷却（`GATEWAY_CHANNEL_COOLDOWN_SECONDS`，默认 30s，0 关闭）；冷却中的渠道/Key 仅在全部冷却时兜底。
- 并发准入：`GATEWAY_MAX_CONCURRENT_REQUESTS`（默认 256，0 不限）准入，超出排队等待 `GATEWAY_QUEUE_TIMEOUT_MS`（默认 5000ms），等待超时返回入口协议 503 `server_busy` + `Retry-After`；`mf_gateway_queue_ms` 记录真实排队等待，`queue_depth` 为真实等待数；流式任务持有 permit 到流结束。
- 流式：SSE 逐事件/逐 chunk 转发；客户端断开时丢弃上游响应（取消上游）并写 `canceled` 事件（无输出 refund；有部分输出按估算部分用量 commit）。上游 `next()` 受 idle 超时（`GATEWAY_STREAM_IDLE_TIMEOUT_SECONDS`，默认 60，0 关闭）与总时长超时（`GATEWAY_STREAM_MAX_DURATION_SECONDS`，默认 1800，0 关闭）约束；超时后取消上游、释放/结算预留并记录 `error_class=stream_idle_timeout|stream_max_duration`；翻译路径输出入口协议错误帧/终止帧，passthrough 可靠结束流。翻译路径遇到上游 200 SSE 内的协议级错误事件（IR `StreamEvent::Error`）时立即停止上游读取并向客户端输出入口协议错误帧，记录 `error_class=upstream_stream_error` 与脱敏 `upstream_error`，任务结束 `outcome=error`、`http_status` 保持实际上游状态；无模型输出走 refund/不扣费，有部分输出（含工具调用参数/输出）按既有 `has_output` 规则计费。错误帧/终止帧发出后客户端断开不误记 `canceled`；终态分类优先级：超时/上游流错误 > 客户端取消。上游流式读取中途断开（`Some(Err)`）翻译路径同样输出入口协议错误帧并记 `stream_broken`。流式 `ledger::commit` 失败（strict）或定价失败不再吞掉：事件记录 `outcome=error`、`error_class=billing_unavailable|pricing_failed`、`http_status=503`、相应错误体与 charge（commit 失败保留已计算 charge 并退款，定价失败用零 charge），同时记指标/日志。
- 错误摘要：`upstream_error{code,type,message,raw_excerpt,http_status}`，`raw_excerpt ≤ 2048` 字节并脱敏 `sk-*`/`Bearer`/URL 凭据（含 query 认证参数 `key`/`api_key`/`token`/`access_token` 及渠道 `auth_query_name`/`extra_query` 参数名）；reqwest 错误消息/attempts 错误文本同样走该脱敏层，翻译路径响应错误会再脱敏消息文本。SSE 解析器单事件上限 1 MiB、缓冲上限 4 MiB，使用游标扫描+末尾一次性 drain 避免逐行 O(n²)，超限丢弃到下一空行重新同步。

### usage / 上下文 / 性能

- 入口请求解析为 `mf-proto` IR 后再估算/转发：prompt 估算按字符/4 向上取整（system + 消息文本 + 工具调用参数/调用输出）并计入媒体输入固定启发式（图片 512 tokens、音频/视频 1024 tokens；不下载/解码媒体，同一内容块计一次）；`max_tokens` 取请求值，缺省取候选路由涉及的上游协议默认值最大值（Anthropic 32000，其余 1024）；TPM 估算 = `prompt + max_tokens`。输出估算与 `has_output` 同样计入工具调用名称/参数（流式 `ToolCallDelta` 与 `StreamAggregate.has_tool_use`）。
- 原始 usage：始终在翻译前从上游原始响应捕获（不裁剪自定义字段）——非流式取上游响应 `usage`；流式由 `mf-proto` 上游流式解码器的 `Usage` 事件收集并按 `merge_stream_usage(last_non_null)` 递归合并（Anthropic `message_start` 输入 + `message_delta` 输出等部分 usage 可正确合并）；缺失时按上游协议形状估算（chat `prompt_tokens`/`completion_tokens`，responses `input_tokens`/`output_tokens`，anthropic `input_tokens`/`output_tokens`，`estimated=true`）。
- 上下文：`trace_id`（`X-Trace-Id` 合法透传或 UUID）、`alias/model`、`upstream_model`、`provider_id/code/name`（模型别名绑定供应商，非渠道）、`channel_id/name`、`upstream_request_id`（`x-request-id`/`request-id`）、`error_class`、`http_status`、`upstream_error`；同样写入每条 Charge 明细 `context`。
- 性能：`queue_ms`（进入→完成鉴权/限流/预留/路由）、`upstream_ttft_ms`（最终 attempt 发送→首字节/chunk）、`ttft_ms`（进入→首 chunk/响应发往客户端）、`duration_ms`、`upstream_duration_ms`、`output_tps`（流式且输出>0：`completion_tokens / (duration_ms - ttft_ms)`）、`stream`、`attempt_count`、`gateway_node`、`inflight_at_start`；`perf{chunk_count,max_chunk_gap_ms,first_chunk_ms,retry_count,attempts[],bytes_in,bytes_out,client_abort,estimated,load_test}`（>1KB 自动裁剪并标 `truncated`）。

### 定价、热账本与事件

- 请求开始 pin `Arc` 快照（`config_revision/fx_revision/snapshot_hash`）与 `requested_at`；使用 `mf_billing::price` + 按上游协议选择的价格表 `CompiledAlias::book_for_protocol(upstream_protocol)`（快照 `mappings_by_protocol` 各协议映射编译为 `books_by_protocol`；缺失回退 `openai_chat` → `default` → 旧 `book`）+ 档位/时段/FX；`group_bp` 取租户 `group_id` 对应 `groups`，缺省 10000。入口协议不影响计费。
- 预留 `R = max(price(...))`：对候选路由涉及的 distinct 上游协议分别按 `{prompt_tokens: 估算 prompt, completion_tokens: max_tokens(default=max over protocols), input_tokens, output_tokens}` 定价后取最大值；结算 `A = charge.charge_cny_micro`（按最终成功 attempt 的上游协议价格表）。
- 计费可观测：`charge.flags.mapping_miss=true` 或 `charge.warnings` 非空触发 WARN 日志 + `mf_gateway_charge_flags_total{flag="mapping_miss|warnings",alias,protocol}`；`overdraft=true` 触发 WARN + `mf_gateway_charge_flags_total{flag="overdraft",...}`（标签仅取快照内 alias/protocol 并有硬上限）。
- Redis 热账本（`mf-bal:{tenant}` 可用额 = balance+credit_limit-frozen，`mf-frozen:{tenant}`，`mf-gen-seq:{tenant}` 代际序列（INCR 无 TTL），`mf-gen:{tenant}` 当前代际（TTL 与热键一致并随操作刷新），`mf-rsv:{request_id}` hash（含 gen，TTL 900s，**仅作记录/清理**））：
  - 热键缺失冷启动按租户单飞（进程内租户锁）串行查询 PG 并原子初始化 `mf-bal`/`mf-frozen`/`mf-gen`，避免高并发下热键过期瞬间重复打 PG；
  - 热键代际（generation）：每次热键缺失冷启动时 `INCR mf-gen-seq` 生成新代际并写入 `mf-gen`；热键存在时沿用当前代际并刷新 TTL；Lua 原子完成初始化/代际判定/结算；
  - reserve（strict）：热键缺失时读 PG `wallets` 冷启动，检查可用额，`bal -= R, frozen += R`，写 `mf-rsv`（含 gen），返回 `LedgerReservation { generation, amount_micro: R }`；不足 402 `quota_exhausted`（不调上游）；
  - commit（strict）：**不依赖 `mf-rsv` 存在**，使用请求持有的 `(R, receipt_gen)` 与 `A`：
    * 热键缺失 → 冷启动 base（新 gen）：`bal = base_available - A, frozen = base_frozen`（不 +R / 不 -R）；
    * 热键存在且当前 gen == receipt_gen → 该预留仍在本代际热账本中：`bal += R - A, frozen = max(frozen - R, 0)`；
    * 热键存在但 gen 不匹配（热键过期后已被其他请求重建/旧预留随旧代际丢失）→ `bal -= A, frozen 不变`；
    * 刷新热键/gen TTL，删除 `mf-rsv`；`bal < 0` 记 `overdraft=true`；
  - refund（strict）：同理：热键缺失 → 冷启动 base 且 `bal = base_available, frozen = base_frozen`（不 +R/-R）；gen 匹配 → `bal += R, frozen = max(frozen - R, 0)`；gen 不匹配 → bal/frozen 无操作；刷新 TTL 并删除 `mf-rsv`；
  - 由此同时保证 BUG-058（单请求热键过期）、BUG-059（rsv 过期）、BUG-063（并发长请求/热键被其他请求重建）结算数值正确；即使热键或 rsv TTL 被缩短为 1s，`bal` 最终为 `initial - ΣA`、`frozen = 0`；
  - soft 模式（`GATEWAY_STRICT_MODE=false`）不预留、不建 rsv，仅预检 `available > 0`；commit 时 `R` 按 0 处理，仅 `bal -= A`（gen 不匹配/缺失分支），frozen 保持不变（通常 0），成功请求余额 = `initial - A`（BUG-062）；
  - 热键每次预留/预检/结算/退款刷新 TTL（默认 300s，可配；`GATEWAY_RESERVE_TTL_SECONDS` 默认 900s）。
- 事件：`XADD mf-usage:stream * schema_version 1 request_id <id> payload <json>`（默认不 MAXLEN 裁剪；仅 `GATEWAY_USAGE_STREAM_MAXLEN>0` 时配置上限）；`payload` 为 schema v1（兼容新增字段）：`{schema_version, request_id, trace_id, tenant_id, key_id, key_prefix, key_name, client_ip, user_agent, user_id, alias, model, upstream_model, provider_*, channel_*, status, outcome, error_class, http_status, upstream_request_id, upstream_error, error, context, requested_at, completed_at, stream, attempt_count, queue_ms, ttft_ms, upstream_ttft_ms, duration_ms, upstream_duration_ms, output_tps, gateway_node, inflight_at_start, perf, raw_usage, usage, request_facts, response_facts, charge, reserve_amount_micro, reserve_mode, overdraft, config_revision, fx_revision, snapshot_hash, entry_protocol, protocol, model_version, version_id…`（`client_ip` 由 TCP peer + 可信代理转发头解析，`user_agent` 取请求头并去控制字符、截断 512 字符；`mf-worker` 落库并在调用日志详情展示）；其中 `entry_protocol` 为本次入口协议、`protocol` 为实际选中/成功 attempt 的上游协议（`context` 内亦含两字段）。XADD 失败写 `{GATEWAY_SPOOL_DIR}/{request_id}.json` 并记录错误日志。
- 非流式 commit 失败（strict）：退款后仍构造并写入 `outcome=error`、`error_class=internal`、`http_status=503`、`error={code:"billing_unavailable",type:"billing_error",...}` 的事件（含 `charge`/`context`/`perf`/`reserve_*` 等可用字段），XADD 失败时同样落 spool，再返回 503 `billing_unavailable`（BUG-060）。

### 快照加载与热更新

- 启动拉取 `GET {GATEWAY_INTERNAL_URL}/internal/gateway/v1/snapshot`（`X-Gateway-Token`）；有快照时带 `since_revision=<config_revision>&since_fx_revision=<fx_revision>`，304/`{not_modified:true}` 视为无变化。
- 消费快照字段（与 `mf-admin` 对齐）：`schema_version/config_revision/fx_revision/snapshot_hash`、`aliases`（`entry_protocols`（serde 默认四协议：`openai_chat`/`openai_responses`/`anthropic_messages`/`gemini_generate_content`）+ `thinking_enabled`/`reasoning_efforts`（schema 默认 `["low","medium","high","xhigh","max"]`，旧快照缺字段兼容）+ items 价格 + `routes`（`route_target_id/version_id/channel_id/upstream_model/protocols/normalize_targets/priority/weight`，REQ-052 起无 `transform`/`capabilities`；REQ-059 起 `normalize_targets` 为 `{入口协议: 目标上游协议}`，缺省 `{}`）+ `mappings_by_protocol`（按协议编译 `books_by_protocol`；缺失回退 `openai_chat`/`default`））、`providers`、`channels`（`base_url`/`protocol_base_urls`/`auth_*`/`extra_headers`）、`channel_keys`（密文）、`virtual_keys`（`key_hash` hex/base64）、`tenants`、`users`、`groups`、`fx`、`holidays`、`settings`、`billing_items`。
- 启动后后台任务订阅 Redis `mf-cfg:rev` + 定时轮询；拉取/校验/编译失败保持旧快照并告警；无快照时 `/readyz` 503、业务 503 `gateway_unavailable`。快照响应体读取有 10s 超时，`compile_snapshot` 放在 `spawn_blocking`；重复 alias name/id、重复 virtual key `key_hash` 均返回编译错误并保持旧快照。
- 每 `GATEWAY_HEARTBEAT_SECONDS` `POST {GATEWAY_INTERNAL_URL}/internal/gateway/v1/nodes/heartbeat` `{node_id, config_revision, fx_revision, started_at}`（失败仅 debug/忽略）。

## 测试

单元测试（鉴权矩阵/加权路由/SSE 解析/usage 合并与估算/错误摘要脱敏截断/限流窗口/Lua 脚本/渠道密钥/Admin 快照形状/soft 结算预留 0）：

```bash
cargo test -p gateway --lib
```

集成测试（`gateway/tests/req037_gateway.rs`）需要隔离 PostgreSQL 与本地 Redis：

```bash
export MF_TEST_DATABASE_URL="postgres://postgres:postgres@127.0.0.1:5432/postgres"  # 可建库的维护库
export MF_TEST_REDIS_URL="redis://127.0.0.1:6380/0"                               # 默认即此值
cargo test -p gateway
```

- `gateway/tests/req041_multi_protocol.rs`：REQ-041 多协议集成测试（mock 上游四协议路径 `chat/completions`、`responses`、`v1/messages`、`v1beta/models/{model}:generateContent|streamGenerateContent`），覆盖三入口×三上游 passthrough/canonical 非流式+流式与 Gemini 原生入口/上游透传、Gemini ↔ OpenAI Chat/Responses 跨协议翻译（非流式+流式）、协议矩阵、不同上游协议 fallback、能力不满足跳过路由、按上游协议模板计费与事件 `entry_protocol`/`protocol`、原始 usage 捕获、`entry_protocols` 403、无可用路由 501、`x-api-key`/Bearer 认证、`/v1/models.supported_entry_protocols`、`protocol_base_urls` 覆盖、入口协议错误格式与凭据脱敏、模型 `reasoning_efforts` 子集回退最终档位原样下发（medium/xhigh）与 Anthropic 上游 `thinking.budget_tokens < max_tokens`（Chat/Responses 入口 × max_tokens=64/1024/2048/4096 × 默认/medium/high）。
- 每个用例创建独立数据库 `mf_gw_req037_<uuid>`/`mf_gw_req041_<uuid>` 并执行迁移 1..N（测试结束 `DROP DATABASE ... WITH (FORCE)`），租户/Key 使用随机 UUID 隔离 Redis 键与事件。
- `MF_TEST_DATABASE_URL` 未设置或 Redis 不可达时集成用例打印 `skip` 并跳过，不阻塞无环境门禁。
- 覆盖：非流式/流式成功（usage 原始 JSON、TTFT、`include_usage` 注入、model 重写、渠道密钥解密头）、429/500 fallback（仅最终成功计费、attempts 记录）、4xx 不 fallback + 错误脱敏、全失败退款与 `GATEWAY_MAX_ATTEMPTS` 上限、客户端断开（无输出 refund / 部分输出估算 commit + 上游取消）、余额不足 402 不调上游、RPM/TPM（租户级+Key级原子）429 + 动态 `Retry-After`、账本 reserve/commit/refund 数值与 PG 冷启动/孤儿 TTL、strict Redis 不可用 503 / soft spool、快照 pub/sub 热更新 + 在途请求 pin + 非法快照保持旧值 + 心跳、事件 XADD 字段与 `/metrics` 解析、`/v1/models` 与 HTTP 鉴权矩阵、并发 `inflight_at_start`/TTFT/计数、无快照 fail-closed、长请求热键 TTL=1s 过期后 commit/refund 数值正确、rsv TTL=1s 过期后 commit/refund 数值正确、两条并发长请求热键过期后结算、长请求在途热键被短请求重建后结算、soft 模式非流式/流式余额=initial-A、非流式 commit 失败仍写事件（XADD 失败落 spool，spool 用例使用基于 `MF_TEST_REDIS_URL` 派生的隔离 db）、`/docs` Swagger UI 页面、`/openapi.json`（openapi 3.1.0/paths/securitySchemes/schemas）、`/` 302 重定向（无快照也可用）。

## 路由目标归一化目标上游协议（REQ-059）

- 快照 `routes[]` 新增 `normalize_targets`（`BTreeMap<String,String>`，serde 默认空对象，旧快照缺字段兼容）；`RouteTarget` 携带该字段用于路由协议选择。
- 路由选择：入口协议 P ∈ route.protocols → 透传不变；P ∉ route.protocols → 若 `normalize_targets[P]` 对应目标协议 ∈ route.protocols 且属于已实现上游协议，**始终使用该配置目标协议做 canonical 翻译**（即使请求含该协议不支持的字段也不静默切换；不支持字段在 canonical 构建阶段丢弃并记录 `dropped_fields`，事件 `protocol` 保持配置目标协议）；未配置目标（或目标不在 protocols/未实现）时回退按 route.protocols 顺序选首个已实现且能力满足的协议（全部不满足保留首个已实现协议回退，无任何已实现协议则跳过路由）。预留按候选路由涉及的 distinct 上游协议逐一定价取最大值，计费价格表取最终成功 attempt 的上游协议（原 `reserve_protocol_for` 已移除），与最终 attempt 的 `upstream_protocol` 一致。
- 测试：`gateway/tests/req041_multi_protocol.rs::route_normalize_targets_selects_configured_upstream_protocol` 覆盖：`protocols=[openai_chat,openai_responses]` 入口 `anthropic_messages` 配置 `{"anthropic_messages":"openai_responses"}` → 上游走 `/responses`（验证请求体 `input`、事件 `entry_protocol/protocol` 与按 `openai_responses` 价格表计费）；未配置 → 走首个 `openai_chat`（metadata 被 Chat 丢弃并记录 `dropped_fields=["metadata"]`）；配置目标不在 `protocols` → 回退 `openai_chat`；配置目标含 Responses 不支持的 `stop_sequences` → 仍使用 `openai_responses`，丢弃 stop（事件 `perf.dropped_fields=["stop"]`）、metadata 保留且 `store=true`，按 Responses 计费且不回退；入口协议在 `protocols` 中时即使配置 `normalize_targets` 仍透传并保留未知字段；`gateway/src/routing/mod.rs` 单测覆盖同一选择逻辑。

## 范围与限制（REQ-041 多协议 MVP）

- 入口与上游适配器实现 `openai_chat` / `openai_responses` / `anthropic_messages` / `gemini_generate_content`（Gemini 支持 AI Studio 与 Vertex AI 渠道端点）；Bedrock 等其余上游、图片/视频/音频专用入口由后续 REQ 实现。
- 能力矩阵覆盖文本/流式/基础工具/system/max_tokens/thinking；`check_request` 在路由能力选择时仍识别 `stop` × `openai_responses`、`top_k` × OpenAI 等不兼容；canonical 转换阶段改为按目标协议白名单丢弃不支持字段并记录 `dropped_fields`；视觉/推理块按已实现映射处理。
- 同协议且路由包含入口协议时始终走 passthrough（保留未知字段与原始响应/SSE）；跨协议走 canonical IR 翻译，响应/SSE 事件字段按入口协议格式生成（usage 映射仅用于展示，计费始终使用上游原始 usage + 上游协议价格表）。
- 非流式请求若客户端在等待期间断开，连接由 axum 取消、预留由 Drop 守卫异步 refund；完整 `canceled` 事件以流式断开路径为准。
- 网关不直接写 PG `wallets/quota_ledger/usage_*`；由 `mf-worker`（REQ-038）消费 `mf-usage:stream` 幂等落库与对账。
- `mf-admin` 内部快照/心跳端点与迁移 0037 属 Admin 侧交付（同一 REQ-037）。
