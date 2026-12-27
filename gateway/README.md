# mf-gateway

ModelFerry 数据面 MVP（REQ-037）：OpenAI 兼容入口 + 虚拟 Key 鉴权/限流 + 路由 fallback + usage/性能采集 + `mf-billing` 定价 + Redis 热账本 + 计费事件 + 快照热加载。

## 目录结构与模块职责

```text
gateway/src/
├── main.rs                      # 唯一二进制入口：日志/配置/AppState 初始化/启动/优雅停机
├── lib.rs                       # crate 根：模块声明 + `pub use app::build_app`
├── app.rs                       # 对外 HTTP 入口：`build_app(state)` 路由装配
├── api/
│   ├── mod.rs
│   ├── error.rs                 # ApiError（OpenAI 兼容错误体 / 上游错误体透传）
│   ├── openapi.rs               # OpenAPI 3.1.0 文档构建（serde_json 手写）
│   └── routes/
│       ├── mod.rs
│       ├── health.rs            # GET /healthz /livez /readyz
│       ├── metrics.rs           # GET /metrics（Prometheus 文本）
│       ├── models.rs            # GET /v1/models
│       ├── chat_completions.rs  # POST /v1/chat/completions
│       └── docs.rs              # GET /docs /openapi.json /（302 → /docs）
├── auth/mod.rs                  # 虚拟 Key 鉴权矩阵（status/审批/过期/租户/用户/白名单）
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
│   ├── mod.rs                   # 公开 chat_completions/models_response/estimate_tpm_tokens + 共享工具
│   ├── chat.rs                  # 非流式主流程：解析→鉴权→限流→预留→路由转发→定价→结算→事件
│   ├── stream.rs                # 流式 SSE 任务：逐 chunk 透传/取消上游/usage/结算/事件
│   ├── telemetry.rs             # AttemptRecord/EventFields/perf 裁剪/事实与 token 统计
│   ├── guards.rs                # InFlightGuard / ReservationGuard（Drop 异步退款）
│   └── models.rs                # /v1/models 响应、estimate_tpm_tokens
├── routing/
│   ├── mod.rs                   # 路由选择（priority/权重/渠道与密钥过滤/缓存解密/上游头）
│   └── ratelimit.rs             # RPM/TPM Redis Lua 滑动窗口限流
├── snapshot/
│   ├── mod.rs                   # 模块重导出（保持 `gateway::snapshot::SnapshotPayload` 等路径）
│   ├── dto.rs                   # SnapshotPayload 与 DTO（与 mf-admin 快照端点对齐）
│   ├── compile.rs               # compile_snapshot：校验并编译价格表/路由/渠道/密钥/FX/节假日
│   └── client.rs                # fetch_snapshot（条件请求/304）与 send_heartbeat
├── state/mod.rs                 # AppState：快照 RwLock、HTTP client、Redis、PG、指标、密钥缓存
└── upstream/
    ├── mod.rs                   # 重导出
    ├── request.rs               # 请求体重写、prompt 估算、非流式响应提取
    ├── sse.rs                   # SseParser/StreamAggregate/resolve_usage
    └── error.rs                 # 上游错误摘要截断（≤2KB）与脱敏
```

**入口链**：`main.rs`（读取 env → `AppState::new` → 拉取快照 → 启动后台刷新/心跳 → `build_app(state)` → `axum::serve` + 优雅停机）→ `app.rs::build_app`（装配 `/docs`、`/openapi.json`、`/`、健康/指标、`/v1/models`、`/v1/chat/completions`）→ `api/routes/*` 处理器（薄封装）→ `pipeline`（`chat.rs`/`stream.rs`/`models.rs`/`telemetry.rs`/`guards.rs`）→ `auth`/`routing`/`upstream`/`billing`/`ledger`/`observability`/`snapshot`。`lib.rs` 只做模块声明与 `pub use app::build_app`。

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
| `GATEWAY_SPOOL_DIR` | `./gateway-spool` | 事件 XADD 失败时的 spool 目录（`{request_id}.json`） |
| `GATEWAY_SNAPSHOT_POLL_SECONDS` | `10` | 快照轮询兜底间隔（另有 `mf-cfg:rev` pub/sub 触发） |
| `GATEWAY_HEARTBEAT_SECONDS` | `15` | 节点心跳间隔（失败忽略） |
| `GATEWAY_RESERVE_TTL_SECONDS` | `900` | `mf-rsv:{request_id}` 预留 TTL |
| `GATEWAY_HOT_KEY_TTL_SECONDS` | `300` | `mf-bal`/`mf-frozen` 热键 TTL（默认覆盖上游超时 120s + 余量；每次预留/结算/退款刷新；缺失时从 PG 冷启动） |
| `GATEWAY_UPSTREAM_TIMEOUT_SECONDS` | `120` | 上游发送/非流式读取超时 |
| `GATEWAY_UPSTREAM_CONNECT_TIMEOUT_SECONDS` | `5` | 上游连接超时 |
| `LOG_LEVEL` | `info` | tracing 过滤级别（复用 `mf-obs`） |

## 端点

| 方法 | 路径 | 说明 |
|---|---|---|
| `POST` | `/v1/chat/completions` | OpenAI Chat 兼容入口（`stream` true/false） |
| `GET` | `/v1/models` | 当前 Key 可访问的 active 已上架模型（`allowed_models` 过滤；空数组拒绝所有模型） |
| `GET` | `/healthz` / `/livez` | 进程存活（200） |
| `GET` | `/readyz` | 已加载快照 → 200；无快照 → 503（fail-closed） |
| `GET` | `/metrics` | Prometheus 文本（`mf_gateway_requests_total`/`errors_total`/`ttft_ms`/`duration_ms`/`upstream_ttft_ms`/`queue_ms`/`inflight`/`queue_depth`/`tokens_total`） |
| `GET` | `/docs` | Swagger UI 页面（FastAPI 风格；`text/html; charset=utf-8`；不鉴权、不访问快照） |
| `GET` | `/openapi.json` | OpenAPI 3.1.0 文档 JSON（不鉴权、不访问快照） |
| `GET` | `/` | 302 重定向到 `/docs` |

### API 文档（Swagger UI / OpenAPI）

- `GET /docs`：200 `text/html; charset=utf-8`，通过 CDN 引入 `swagger-ui-dist@5` CSS/JS，`SwaggerUIBundle({ url: '/openapi.json', dom_id: '#swagger-ui', deepLinking: true, persistAuthorization: true, ... })`，页面标题 `ModelFerry Gateway Docs`，风格干净类似 FastAPI（隐藏默认 topbar、精简页脚）。
- `GET /openapi.json`：OpenAPI `3.1.0` JSON；`info.title = "ModelFerry Gateway API"`、`info.version = CARGO_PKG_VERSION`、`servers: [{"url": "/"}]`、tags；paths 覆盖 `POST /v1/chat/completions`（Bearer；ChatCompletionRequest schema 含 `model`/`messages` 必填及 `stream`/`max_tokens`/`temperature`/`top_p`/`tools`/`tool_choice`/`stream_options.include_usage`，`additionalProperties: true`；200 同时声明 `application/json` 与 `text/event-stream`；400/401/403/429/500/502/503 引用 ErrorResponse）、`GET /v1/models`、`/healthz`、`/livez`、`/readyz`（200/503）、`/metrics`（`text/plain`）以及 `/docs`、`/openapi.json`；`components.securitySchemes.bearerAuth`（`type: http`, `scheme: bearer`）；包含 `ChatCompletionRequest`/`ChatCompletionResponse`/`ModelList`/`Model`/`ErrorResponse`/`HealthResponse` 等 schema 与 request/response 示例。
- `GET /`：302 `Location: /docs`。
- 文档端点不鉴权、不访问快照；无快照时 `/docs`、`/openapi.json` 仍返回 200（`/readyz` 仍 503、业务仍 fail-closed）。

### 鉴权与错误体

`Authorization: Bearer sk-mf-...`；按快照 `virtual_keys.key_hash`（SHA-256，hex/base64 兼容）查找。校验顺序：格式 → 哈希（401 `invalid_api_key`）→ `status=active`（403 `key_disabled`）→ `approval_status`（`key_pending_approval`/`key_rejected`）→ `expires_at`（`key_expired`）→ 租户 active（`tenant_disabled`）→ 创建者/分配用户 active（`user_disabled`）→ `allowed_models` 空或不含请求 model（403 `model_not_allowed`，大小写不敏感）。错误统一 OpenAI 兼容：`{"error":{"message","type","param","code"}}`。

### 限流

`virtual_keys.rpm_limit/tpm_limit`（NULL 不限）使用 Redis Lua 滑动窗口（60s）：
`mf-rl:{key_id}:rpm`、`mf-rl:{key_id}:tpm`。TPM 按估算 `prompt + max_tokens`（缺省 max_tokens=1024）计；超限 429 `rate_limit_exceeded` + `Retry-After: 60`；strict 模式 Redis 不可用返回 503 `billing_unavailable`。

### 路由与转发

- 模型别名必须 `status=active` 且有生效版本路由（快照已按 active 版本筛选），否则 404 `model_not_found`。
- 路由按 `priority` 升序；同优先级按 `weight` 加权随机无放回；过滤停用渠道/不可用渠道密钥（`status=active`、`weight>0`、未过期）；无可用目标 503 `no_available_channel`。
- 变换方式由入口协议与路由 `protocols` 自动推导（REQ-052，快照/配置不再有 `transform`）：入口协议 ∈ 路由 `protocols` → `passthrough` 透传；否则选择路由中首个已实现的上游协议做协议翻译（`routing::resolve_route_transform`）。
- MVP 仅实现 `openai_chat` 入口与上游适配器：路由 `protocols` 不含 `openai_chat`（且入口不是 `openai_chat` 透传）时跳过；全部不支持返回 501 `protocol_not_supported`。历史快照中多余的 `transform`/`capabilities` 字段按 serde 默认忽略。
- 上游 URL：`effective_base = protocol_base_urls["openai_chat"] ?? base_url`，`trim_end_matches('/') + "/chat/completions"`（不自动补 `/v1`）。
- 认证头按渠道 `auth_type`（`bearer`/`api_key_header`/`none`）、`auth_header_name`、`auth_value_prefix` 与 `extra_headers` 生成；`secret_ciphertext` 以 `CHANNEL_SECRET_KEY` 做 AES-256-GCM `v1:` 解密（按 key id+密文内存缓存，不落日志/事件）。
- 请求体：`model` 重写为路由 `upstream_model`；`stream=true` 且 `stream_options.include_usage` 未显式设置时注入 `true`；其他字段透传。
- fallback：连接错误/超时/上游 429/5xx 尝试下一候选，最多 `GATEWAY_MAX_ATTEMPTS` 次；上游 4xx（除 429）不 fallback 并透传/归一错误体；全部失败返回最后上游状态（连接类错误 502）并归一错误体。
- 流式：SSE 逐 chunk 无缓冲透传；客户端断开时丢弃上游响应（取消上游）并写 `canceled` 事件（无输出 refund；有部分输出按估算部分用量 commit）。
- 错误摘要：`upstream_error{code,type,message,raw_excerpt,http_status}`，`raw_excerpt ≤ 2048` 字节并脱敏 `sk-*`/`Bearer`/URL 凭据。

### usage / 上下文 / 性能

- 原始 usage：非流式取响应 `usage`；流式按 `merge_stream_usage(last_non_null)` 合并各 chunk 的非空 `usage`；缺失时估算（prompt：请求文本、completion：输出文本，字符/4 向上取整，`estimated=true`）。
- 上下文：`trace_id`（`X-Trace-Id` 合法透传或 UUID）、`alias/model`、`upstream_model`、`provider_id/code/name`（模型别名绑定供应商，非渠道）、`channel_id/name`、`upstream_request_id`（`x-request-id`/`request-id`）、`error_class`、`http_status`、`upstream_error`；同样写入每条 Charge 明细 `context`。
- 性能：`queue_ms`（进入→完成鉴权/限流/预留/路由）、`upstream_ttft_ms`（最终 attempt 发送→首字节/chunk）、`ttft_ms`（进入→首 chunk/响应发往客户端）、`duration_ms`、`upstream_duration_ms`、`output_tps`（流式且输出>0：`completion_tokens / (duration_ms - ttft_ms)`）、`stream`、`attempt_count`、`gateway_node`、`inflight_at_start`；`perf{chunk_count,max_chunk_gap_ms,first_chunk_ms,retry_count,attempts[],bytes_in,bytes_out,client_abort,estimated,load_test}`（>1KB 自动裁剪并标 `truncated`）。

### 定价、热账本与事件

- 请求开始 pin `Arc` 快照（`config_revision/fx_revision/snapshot_hash`）与 `requested_at`；使用 `mf_billing::price`（快照 alias 价格表 + `mappings_by_protocol["openai_chat"]` + 档位/时段/FX；`group_bp` 取租户 `group_id` 对应 `groups`，缺省 10000）。
- 预留 `R = price({prompt_tokens: 估算 prompt, completion_tokens: max_tokens})`；结算 `A = charge.charge_cny_micro`。
- Redis 热账本（`mf-bal:{tenant}` 可用额 = balance+credit_limit-frozen，`mf-frozen:{tenant}`，`mf-gen-seq:{tenant}` 代际序列（INCR 无 TTL），`mf-gen:{tenant}` 当前代际（TTL 与热键一致并随操作刷新），`mf-rsv:{request_id}` hash（含 gen，TTL 900s，**仅作记录/清理**））：
  - 热键代际（generation）：每次热键缺失冷启动时 `INCR mf-gen-seq` 生成新代际并写入 `mf-gen`；热键存在时沿用当前代际并刷新 TTL；Lua 原子完成初始化/代际判定/结算；
  - reserve（strict）：热键缺失时读 PG `wallets` 冷启动，检查可用额，`bal -= R, frozen += R`，写 `mf-rsv`（含 gen），返回 `LedgerReservation { generation, amount_micro: R }`；不足 429 `quota_exhausted`（不调上游）；
  - commit（strict）：**不依赖 `mf-rsv` 存在**，使用请求持有的 `(R, receipt_gen)` 与 `A`：
    * 热键缺失 → 冷启动 base（新 gen）：`bal = base_available - A, frozen = base_frozen`（不 +R / 不 -R）；
    * 热键存在且当前 gen == receipt_gen → 该预留仍在本代际热账本中：`bal += R - A, frozen = max(frozen - R, 0)`；
    * 热键存在但 gen 不匹配（热键过期后已被其他请求重建/旧预留随旧代际丢失）→ `bal -= A, frozen 不变`；
    * 刷新热键/gen TTL，删除 `mf-rsv`；`bal < 0` 记 `overdraft=true`；
  - refund（strict）：同理：热键缺失 → 冷启动 base 且 `bal = base_available, frozen = base_frozen`（不 +R/-R）；gen 匹配 → `bal += R, frozen = max(frozen - R, 0)`；gen 不匹配 → bal/frozen 无操作；刷新 TTL 并删除 `mf-rsv`；
  - 由此同时保证 BUG-058（单请求热键过期）、BUG-059（rsv 过期）、BUG-063（并发长请求/热键被其他请求重建）结算数值正确；即使热键或 rsv TTL 被缩短为 1s，`bal` 最终为 `initial - ΣA`、`frozen = 0`；
  - soft 模式（`GATEWAY_STRICT_MODE=false`）不预留、不建 rsv，仅预检 `available > 0`；commit 时 `R` 按 0 处理，仅 `bal -= A`（gen 不匹配/缺失分支），frozen 保持不变（通常 0），成功请求余额 = `initial - A`（BUG-062）；
  - 热键每次预留/预检/结算/退款刷新 TTL（默认 300s，可配；`GATEWAY_RESERVE_TTL_SECONDS` 默认 900s）。
- 事件：`XADD mf-usage:stream MAXLEN ~ 100000 * schema_version 1 request_id <id> payload <json>`；`payload` 为 schema v1：`{schema_version, request_id, trace_id, tenant_id, key_id, key_prefix, key_name, user_id, alias, model, upstream_model, provider_*, channel_*, status, outcome, error_class, http_status, upstream_request_id, upstream_error, error, context, requested_at, completed_at, stream, attempt_count, queue_ms, ttft_ms, upstream_ttft_ms, duration_ms, upstream_duration_ms, output_tps, gateway_node, inflight_at_start, perf, raw_usage, usage, request_facts, response_facts, charge, reserve_amount_micro, reserve_mode, overdraft, config_revision, fx_revision, snapshot_hash, entry_protocol, protocol, model_version, version_id}`。XADD 失败写 `{GATEWAY_SPOOL_DIR}/{request_id}.json` 并记录错误日志。
- 非流式 commit 失败（strict）：退款后仍构造并写入 `outcome=error`、`error_class=internal`、`http_status=503`、`error={code:"billing_unavailable",type:"billing_error",...}` 的事件（含 `charge`/`context`/`perf`/`reserve_*` 等可用字段），XADD 失败时同样落 spool，再返回 503 `billing_unavailable`（BUG-060）。

### 快照加载与热更新

- 启动拉取 `GET {GATEWAY_INTERNAL_URL}/internal/gateway/v1/snapshot`（`X-Gateway-Token`）；有快照时带 `since_revision=<config_revision>&since_fx_revision=<fx_revision>`，304/`{not_modified:true}` 视为无变化。
- 消费快照字段（与 `mf-admin` 对齐）：`schema_version/config_revision/fx_revision/snapshot_hash`、`aliases`（items 价格 + `routes`（`route_target_id/version_id/channel_id/upstream_model/protocols/priority/weight`，REQ-052 起无 `transform`/`capabilities`）+ `mappings_by_protocol["openai_chat"]` 原始映射配置）、`providers`、`channels`（`base_url`/`protocol_base_urls`/`auth_*`/`extra_headers`）、`channel_keys`（密文）、`virtual_keys`（`key_hash` hex/base64）、`tenants`、`users`、`groups`、`fx`、`holidays`、`settings`、`billing_items`。
- 启动后后台任务订阅 Redis `mf-cfg:rev` + 定时轮询；拉取/校验/编译失败保持旧快照并告警；无快照时 `/readyz` 503、业务 503 `gateway_unavailable`。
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

- 每个用例创建独立数据库 `mf_gw_req037_<uuid>` 并执行迁移 1..N（测试结束 `DROP DATABASE ... WITH (FORCE)`），租户/Key 使用随机 UUID 隔离 Redis 键与事件。
- `MF_TEST_DATABASE_URL` 未设置或 Redis 不可达时集成用例打印 `skip` 并跳过，不阻塞无环境门禁。
- 覆盖：非流式/流式成功（usage 原始 JSON、TTFT、`include_usage` 注入、model 重写、渠道密钥解密头）、429/500 fallback（仅最终成功计费、attempts 记录）、4xx 不 fallback + 错误脱敏、全失败退款与 `GATEWAY_MAX_ATTEMPTS` 上限、客户端断开（无输出 refund / 部分输出估算 commit + 上游取消）、余额不足 429 不调上游、RPM/TPM 429 + `Retry-After`、账本 reserve/commit/refund 数值与 PG 冷启动/孤儿 TTL、strict Redis 不可用 503 / soft spool、快照 pub/sub 热更新 + 在途请求 pin + 非法快照保持旧值 + 心跳、事件 XADD 字段与 `/metrics` 解析、`/v1/models` 与 HTTP 鉴权矩阵、并发 `inflight_at_start`/TTFT/计数、无快照 fail-closed、长请求热键 TTL=1s 过期后 commit/refund 数值正确、rsv TTL=1s 过期后 commit/refund 数值正确、两条并发长请求热键过期后结算、长请求在途热键被短请求重建后结算、soft 模式非流式/流式余额=initial-A、非流式 commit 失败仍写事件（XADD 失败落 spool，spool 用例使用基于 `MF_TEST_REDIS_URL` 派生的隔离 db）、`/docs` Swagger UI 页面、`/openapi.json`（openapi 3.1.0/paths/securitySchemes/schemas）、`/` 302 重定向（无快照也可用）。

## 范围与限制（REQ-037 MVP）

- 仅实现 `openai_chat` 入口与上游协议；`/v1/responses`、`/v1/messages` 与跨协议 IR 翻译由 REQ-041 实现。
- 非流式请求若客户端在等待期间断开，连接由 axum 取消、预留由 Drop 守卫异步 refund；完整 `canceled` 事件以流式断开路径为准。
- 网关不直接写 PG `wallets/quota_ledger/usage_*`；由 `mf-worker`（REQ-038）消费 `mf-usage:stream` 幂等落库与对账。
- `mf-admin` 内部快照/心跳端点与迁移 0037 属 Admin 侧交付（同一 REQ-037）。
