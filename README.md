# ModelFerry（模渡）

模型代理中转站：把每一次推理，渡给合适的模型。

ModelFerry（模渡）是一个面向多租户的 LLM 模型代理网关与运营平台，提供管理端、租户门户、多协议网关与后台 Worker：支持 OpenAI / Anthropic / Gemini 等协议转发、多供应商渠道路由与 fallback、模型定价与用量计费、租户与 API Key 管理、充值审核与钱包账本、用量审计，以及邮件验证码登录和业务通知。

## 界面预览

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/admin-dashboard.png" alt="管理端 · 仪表盘" /></td>
    <td width="50%"><img src="docs/screenshots/admin-usage-logs.png" alt="管理端 · 用量日志" /></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/portal-login.png" alt="门户 · 登录（密码 / 验证码）" /></td>
    <td width="50%"><img src="docs/screenshots/portal-models.png" alt="门户 · 模型广场" /></td>
  </tr>
</table>

## 核心能力

- **多协议网关**：对外提供 OpenAI Chat/Responses、Anthropic Messages、Gemini generateContent 入口与兼容模型发现端点，支持上游协议翻译与透传、SSE 流式响应（idle/总时长超时与协议错误终帧）、路由优先级/权重 fallback、渠道 Key 轮换与失败冷却、并发准入、RPM/TPM 限流与虚拟 Key 鉴权。
- **计费与账本**：模型价格、分时规则、折扣、汇率换算与用量映射；Redis 热账本 + PostgreSQL 账本落库，支持充值审核、人工调账与完整审计。
- **管理端**：仪表盘、租户与管理员、供应商/渠道/模型/路由目标、定价与限流、充值审核、钱包账本、用量日志/账单、审计日志与系统设置；侧栏分组可折叠，列表默认每页 10 条。
- **租户门户**：租户注册与成员邀请、邮箱验证码登录（或邮箱 + 密码）、模型广场、API Key 申请/审批、充值申请、用量账单与请求日志、成员管理。
- **邮件通知**：7 类 HTML 邮件模板（登录/租户注册/成员邀请验证码、渠道 Key 过期提醒、充值待审核/通过/驳回），采用平台品牌样式并内嵌 Logo，同时提供纯文本兜底。
- **后台 Worker**：消费 usage 事件幂等落库、汇率刷新、账务对账、孤儿预留回收与 spool 重投。

## 仓库结构

```text
backend/             mf-admin 控制面 API（bin mf-admin）与 mf-worker（bin mf-worker），内嵌 SQL 迁移
backend/README.md    后端目录结构、接口面与业务模块约定
crates/              公共库：mf-config / mf-store / mf-obs / mf-billing / mf-proto 等
gateway/             mf-gateway 数据面服务：多协议入口、鉴权/限流/路由转发、计费/热账本、快照热加载
gateway/README.md    网关配置与端点说明
frontend/            React + TypeScript 前端 workspace（apps/admin 管理端、apps/portal 租户门户）
frontend/README.md   前端开发、构建与测试说明
docs/screenshots/    README 界面截图
.github/workflows/   GitHub Actions CI
```

## 本地启动

前置：Rust stable 工具链、PostgreSQL；前端需要 Node.js 24+ 与 npm。

```bash
cp .env.example .env
cargo build --workspace
cargo run -p mf-admin
```

服务默认监听 `0.0.0.0:8080`。`DB_AUTO_MIGRATE` 默认为 `true`，启动时自动执行内嵌迁移（多副本通过 PostgreSQL session advisory lock 串行化）。

### 网关数据面（mf-gateway）

网关数据面 `mf-gateway`（REQ-037，默认监听 `0.0.0.0:8090`）需连接已启动的 `mf-admin` 拉取内部配置快照：

```bash
cargo run -p gateway --bin mf-gateway
```

- `GATEWAY_INTERNAL_URL` 指向 `mf-admin` 地址，`GATEWAY_INTERNAL_TOKEN` 必须与 `mf-admin` 的 `GATEWAY_INTERNAL_TOKEN` 一致；`mf-admin` 的 `GET /internal/gateway/v1/snapshot` 与 `POST /internal/gateway/v1/nodes/heartbeat` 使用 `X-Gateway-Token` 鉴权（未配置 token 返回 503，缺失 401、错误 403）。快照支持 `since_revision`/`since_fx_revision` 条件请求（304），网关启动拉取后通过 Redis `mf-cfg:rev` 通知 + 10s 轮询热更新并定期上报节点心跳。
- 对外提供 `POST /v1/chat/completions`、`POST /v1/responses`、`POST /v1/messages`、`POST /v1beta/models/{model}:generateContent|streamGenerateContent`，以及 `GET /v1/models`、`GET /v1/models/{model}`、`GET /v1beta/models`、`GET /v1beta/models/{model}`、`POST /v1/messages/count_tokens`（估算）、`/healthz` `/livez` `/readyz` `/metrics`；虚拟 Key 鉴权/审批/白名单（模型发现兼容 Bearer/`x-api-key`/`x-goog-api-key`/`?key=`）、RPM/TPM 限流、路由 fallback、渠道 Key 轮换与冷却、usage/性能采集、`mf-billing` 定价、Redis 热账本与 `mf-usage:stream` 事件（失败写 spool）；所有响应带 `x-trace-id`，错误响应缺 `x-request-id` 时以 trace id 兜底。
- 网关自身环境变量（`GATEWAY_BIND_ADDR`、`DATABASE_URL`、`REDIS_URL`、`CHANNEL_SECRET_KEY` 等）与端点细节见 `gateway/README.md`；内部快照字段与迁移 0037（配置版本触发器覆盖 `virtual_keys`/`tenants`/`users`/`holiday_calendar`）见 `backend/README.md`。

### 前端开发

管理端与门户在 `frontend/` workspace 下，Vite 默认把 `/api` 代理到 `http://127.0.0.1:8080`（可通过 `VITE_PROXY_TARGET` 覆盖）：

```bash
cd frontend
npm ci

# 管理端：http://127.0.0.1:5173
npm run dev:admin

# 租户门户：http://127.0.0.1:5174
npm run dev:portal
```

常用校验命令：

```bash
npm run typecheck
npm run lint
npm run build:admin
npm run build:portal
npm run test:admin
npm run test:portal
```

非 `localhost` / `http://127.0.0.1` 的 HTTP 页面没有 WebCrypto 安全上下文，密码登录/改密所需的凭证加密不可用；本地联调建议使用 HTTPS 或浏览器安全源配置，详见 `frontend/README.md`。

### 构建镜像

Docker 构建上下文为仓库根目录（`frontend` 构建上下文为 `frontend/`）：

```bash
# 控制面 API 与 Worker 共用同一个后端镜像
docker build --build-arg CARGO_BUILD_JOBS=4 -f backend/Dockerfile -t mf-api:local .
docker tag mf-api:local mf-worker:local

# 数据面网关
docker build -f gateway/Dockerfile -t mf-gateway:local .

# 管理端 / 门户静态站点
docker build --target admin -f frontend/Dockerfile -t mf-frontend:local frontend
docker build --target portal -f frontend/Dockerfile \
  --build-arg VITE_GATEWAY_PUBLIC_BASE_URL=https://gateway.example.com \
  -t mf-portal-frontend:local frontend
```

Worker 容器使用同一后端镜像，并将启动命令覆盖为 `/usr/local/bin/mf-worker`。Kubernetes 部署时先运行 `mf-admin migrate`（独立 Job 或初始化容器），再滚动 API/Worker/Gateway；生产环境需通过 Secret 注入 `DB_PRIMARY_URL`、`JWT_SECRET`、`AUTH_LOGIN_PRIVATE_KEY`、`CHANNEL_SECRET_KEY`、`GATEWAY_INTERNAL_TOKEN`、SMTP 等变量，不要把真实密钥写入镜像或 Git。本地 k8s 清单提供 `mf-spool` RWX PVC，同时挂载到 `mf-gateway`（`/var/lib/mf-spool`）与 `mf-worker`（`GATEWAY_SPOOL_DIR`）用于 Redis 故障时 spool 补投；`mf-gateway` Ingress 屏蔽公网 `/metrics`，可另通过 `GATEWAY_METRICS_TOKEN` 启用 token 鉴权。

## 初始超级管理员

首次以 `serve` 启动并完成迁移后，如果 `admin_users` 为空，服务会自动创建超级管理员：

- 登录名：`admin`
- 初始密码：`model_ferry@123`
- 默认邮箱：`admin@model-ferry.local`
- 角色：`super_admin`，状态：`active`，显示名：`超级管理员`

**该初始密码是公开默认值，首次登录后请立即修改。** 初始化只在空表时执行；重复或并发启动不会重复创建，`mf-admin migrate` 不会创建管理员。创建时密码以随机盐 Argon2id PHC 哈希写入，启动日志只提示尽快修改默认密码，不输出密码或哈希。

管理端不提供自助注册，也不存在公开的创建管理员接口；仅超级管理员可以添加和分配管理员账号（账号管理能力由后续需求提供）。

## 环境变量

| 变量 | 必填 | 默认值 | 说明 |
|------|------|--------|------|
| `APP_ENV` | 否 | `dev` | 运行环境标识 |
| `HTTP_ADDR` | 否 | `0.0.0.0:8080` | 监听地址 |
| `LOG_LEVEL` | 否 | `info` | tracing EnvFilter 指令 |
| `DB_PRIMARY_URL` | 是 | - | primary 数据库连接串；缺失时启动失败 |
| `DB_REPLICA_URL` | 否 | - | replica 连接串；缺省时 reader 回退 primary 并输出 warning |
| `DB_AUTO_MIGRATE` | 否 | `true` | 启动时是否自动迁移 |
| `DB_MAX_CONNS` | 否 | sqlx 默认 | 每个连接池最大连接数 |
| `SHUTDOWN_TIMEOUT_SECS` | 否 | `25` | 收到停机信号后等待在途请求排空的秒数 |
| `JWT_SECRET` | 是 | - | 管理员 JWT 的 HS256 签名密钥，至少 32 个字符；缺失或过短时启动失败。请使用 `openssl rand -base64 48` 等命令生成，勿使用示例占位值 |
| `JWT_TTL_SECONDS` | 否 | `28800` | 管理员访问令牌与会话有效期（秒），必须为正整数；默认 8 小时 |
| `TRUSTED_PROXIES` | 否 | 空 | 逗号分隔的可信反向代理 IPv4/IPv6 地址或 CIDR；仅当 TCP peer 命中时才采信 `X-Forwarded-For`/`X-Real-IP`，默认完全忽略转发头，防止来源 IP 伪造 |
| `AUTH_LOGIN_PRIVATE_KEY` | 非 dev 必填 | dev 临时生成 | 凭证加密私钥：PKCS8 DER 的 base64 单行，或 PEM（`-----BEGIN PRIVATE KEY-----`）。所有副本必须共享同一把私钥；不得提交到仓库或写入日志 |
| `AUTH_LOGIN_KEY_ID` | 否 | `v1` | 凭证加密密钥标识；挑战响应中的 `key_id` 必须与服务端一致，多副本必须一致 |
| `CHANNEL_SECRET_KEY` | prod 必填 | dev/test 留空派生 | 渠道密钥 AES-256-GCM 加密密钥：标准 base64 编码的 32 字节；`APP_ENV=prod` 缺失或格式非法时启动失败。dev/test 留空时由 `JWT_SECRET` 按 `SHA-256("model-ferry:channel-secret:v1:" || JWT_SECRET)` 派生并输出 WARNING。轮换该值（或派生场景的 `JWT_SECRET`）会使既有渠道密钥无法解密，需通过 `PATCH /api/admin/v1/channels/{id}/keys/{key_id}` 重录 secret |
| `ADMIN_INITIAL_USERNAME` | 否 | `admin` | 初始超级管理员用户名；去除首尾空白后必须为 1~64 个字符 |
| `ADMIN_INITIAL_EMAIL` | 否 | `admin@model-ferry.local` | 初始超级管理员邮箱；必须匹配 `^\S+@\S+$`，按输入原样保存，按小写比较唯一性 |
| `ADMIN_INITIAL_PASSWORD` | 否 | `model_ferry@123` | 初始超级管理员密码；至少 8 个字符且 UTF-8 字节数不超过 1024。仅用于首次创建时的 Argon2id 哈希，不会写入日志 |
| `PORTAL_PUBLIC_URL` | 否 | 空 | 门户公开地址（如 `https://portal.example.com`），用于拼接成员邀请链接 `{PORTAL_PUBLIC_URL}/register?token=...`；自动去除首尾空白与结尾 `/`，留空时接口返回相对路径 `/register?token=...` |
| `SMTP_HOST` | prod 必填 | 空 | SMTP 服务器主机名或 IP（不能带 scheme）。dev/test 留空时不发送邮件，验证码只写入数据库并在发码响应返回 `dev_code` 便于本地调试；prod 缺失启动失败 |
| `SMTP_PORT` | 否 | 587（starttls）/465（tls）/25（none） | SMTP 端口，1~65535 |
| `SMTP_USERNAME` | 否 | 空 | SMTP 登录用户名；与 `SMTP_PASSWORD` 必须成对出现 |
| `SMTP_PASSWORD` | 否 | 空 | SMTP 登录密码，日志与 Debug 输出均脱敏 |
| `SMTP_FROM` | 设置 `SMTP_HOST` 时必填 | 空 | 发件人纯邮箱地址，如 `no-reply@example.com` |
| `SMTP_TLS` | 否 | `starttls` | SMTP TLS 模式：`starttls`（默认）、`tls`（SMTPS 465）或 `none`（本地调试） |
| `CHANNEL_KEY_EXPIRY_REMIND_DAYS` | 否 | `7` | 渠道密钥过期提醒窗口（天），整数 1~365；非法值启动失败并指出变量名 |
| `CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS` | 否 | `3600` | 渠道密钥过期后台扫描周期（秒），整数 30~86400；非法值启动失败并指出变量名 |

`.env` 可由 dotenvy 从进程工作目录加载，勿提交真实凭据。`.dockerignore` 已排除 `.env` 与 `.env.*`（仅保留 `.env.example` 占位模板），本地凭据不会进入 Docker 构建上下文。

`JWT_SECRET` 对所有子命令均为必填；缺失、为空或少于 32 个字符时进程启动即失败并指出变量名。`JWT_TTL_SECONDS` 缺失或为空时使用 `28800`，为 `0`、负数或非整数时启动失败。`ADMIN_INITIAL_*` 可单独覆盖，未设置或留空时使用各自默认值；用户名、邮箱或密码不合法时启动 fail-fast，错误信息包含对应变量名。旧的 `ADMIN_SEED_*` 已被移除且不再生效。`Config` 的 `Debug` 输出不会显示 JWT 密钥、凭证私钥或初始密码。

`TRUSTED_PROXIES` 支持裸 IP（等价于 /32 或 /128）与 IPv4/IPv6 CIDR，例如 `10.0.0.0/8,172.16.0.0/12,127.0.0.1`；格式非法时启动失败并指出变量名。部署在反向代理之后时，必须把**所有**中间代理地址加入该列表，并按代理层数确认 `X-Forwarded-For` 的追加行为；未命中可信列表的 peer 一律只记录 TCP 来源。审计 `audit_logs.ip_address` 与访问日志的 `client_ip` 使用同一解析结果，系统事件（如 `admin_seeded`）可为空。

`AUTH_LOGIN_PRIVATE_KEY` 用于服务端解密前端 WebCrypto 凭证信封（RSA-OAEP-256 + AES-256-GCM），TLS 仍然必需。生成示例（PKCS8 DER base64 单行）：

```bash
openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out login.pem
openssl pkcs8 -topk8 -nocrypt -in login.pem -outform DER | openssl base64 -A
```

也可直接使用 `openssl genpkey` 生成的 PEM 内容。`APP_ENV=dev` 且未配置时启动会临时生成 RSA-2048 并输出 WARN，重启后旧密文失效；非 dev 缺失或私钥非法时启动 fail-fast。多副本必须共享同一私钥与 `AUTH_LOGIN_KEY_ID`，否则挑战无法跨实例消费。挑战记录只保存 SHA-256 哈希，TTL 120 秒且一次性消费。

`CHANNEL_SECRET_KEY` 仅接受标准 base64 解码后恰好 32 字节的值（可用 `openssl rand -base64 32` 生成）；`APP_ENV=prod` 缺失或非法时启动 fail-fast，不回退到 JWT 派生。dev/test 留空时按上述域分离公式从 `JWT_SECRET` 派生（启动输出 WARNING，生产仍建议显式配置）。该密钥只用于渠道密钥池的 AES-256-GCM 加密，不进入任何 API 响应或审计；轮换密钥（显式值或派生源 `JWT_SECRET`）后旧密文无法解密，当前版本不支持自动重加密，需按渠道密钥重录 secret。

## 邮件通知

SMTP 配置通过环境变量注入（`SMTP_HOST`、`SMTP_PORT`、`SMTP_USERNAME`、`SMTP_PASSWORD`、`SMTP_FROM`、`SMTP_TLS`）；以 163 邮箱为例使用 `smtp.163.com`、`SMTP_PORT=465`、`SMTP_TLS=tls`，`SMTP_PASSWORD` 使用邮箱授权码并通过 Secret 注入。未配置 SMTP 时，dev/test 仅写库并返回 `dev_code`，不实际发信；生产环境必须在 Secret 中配置。

当前外发邮件共 7 类模板，均采用 HTML + 纯文本兜底（`multipart/alternative`），HTML 为带内嵌 Logo 的品牌卡片风格：

| 场景 | 收件人 | 触发 |
|------|--------|------|
| 租户注册验证码 | 注册邮箱 | 开放注册发送验证码 |
| 成员邀请注册验证码 | 被邀请邮箱 | 成员邀请注册发送验证码（含邀请注册链接） |
| 门户登录验证码 | 登录邮箱 | 门户「验证码登录」发送验证码 |
| 渠道密钥即将过期提醒 | 启用状态的管理员（排除内置 `admin`） | 后台定时扫描 / `notify-expiry` |
| 待审核充值申请 | 启用状态的管理员 | 门户提交充值申请 |
| 充值申请已通过 | 充值申请人 | 管理员审核通过 |
| 充值申请未通过 | 充值申请人 | 管理员审核驳回（含驳回原因） |

充值通知邮件发送失败只记录日志，不回滚充值申请或审核结果；SMTP 投递失败的错误信息会先脱敏再写入日志。

## 迁移

```bash
cargo run -p mf-admin -- migrate
```

`migrate` 子命令执行迁移后退出，不启动 HTTP。设置 `DB_AUTO_MIGRATE=false` 可关闭启动自动迁移。当前内嵌迁移版本为 `0001~0053`（以 `backend/migrations/` 目录为准），覆盖管理员认证/会话、门户注册与邀请、门户登录验证码、API Key、渠道与密钥池、模型路由与价格、分时规则、用量与计费、充值/钱包账本、汇率、折扣、限流、审计与配置版本、渠道密钥过期提醒等表结构与种子数据。`0053_portal_login_email_code.sql` 将邮箱验证码用途扩展为 `tenant_register` / `member_register` / `portal_login`。已应用的迁移文件不再修改，新增能力通过追加版本迁移实现。

`notify-expiry` 子命令执行一次渠道密钥过期扫描并发送提醒邮件后退出：SMTP 未配置时记日志并退出 0；SMTP 已配置但发送失败时以非 0 退出且不写去重记录。`serve` 在 SMTP 已配置时启动后台定时扫描（启动后立即扫描一次，之后按 `CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS` 周期执行），SMTP 未配置时不启动并记日志。

`migrate` 不会创建管理员。`serve` 启动时在迁移步骤完成后检查 `admin_users`：仅当表为空时创建一个 `role=super_admin`、`status=active`、显示名为 `超级管理员` 的管理员，用户名、邮箱和密码取 `ADMIN_INITIAL_*` 或对应的内置默认值。邮箱按输入原样保存，密码以带随机盐的 Argon2id PHC 字符串写入 `password_hash`，并在同一事务内写入 `admin_seeded` 审计（`detail.source=auto_init`）。重复启动或表非空时跳过并输出说明日志；修改环境变量不会覆盖既有管理员。启动日志不包含初始密码或哈希。

### 构建与嵌入迁移

`sqlx::migrate!` 在编译期把 `backend/migrations/*.sql` 嵌入 `mf-store`。`crates/mf-store/build.rs` 对迁移目录输出 `cargo:rerun-if-changed`，新增、修改或删除迁移文件后，普通 `cargo build -p mf-admin`（或 `cargo run -p mf-admin`）会自动重新编译 `mf-store` 与 `mf-admin`，不需要改动 Rust 源码。

若怀疑构建缓存异常（例如迁移文件已变化，但新二进制没有对应版本），执行 `cargo clean -p mf-store` 后重新 `cargo build -p mf-admin`，强制重编译嵌入迁移的 crate。

### 迁移后版本一致性校验

`mf-admin migrate` 与启动时的自动迁移（`DB_AUTO_MIGRATE=true`）在迁移执行完成后会查询 `_sqlx_migrations` 的 `version`、`success`，并与二进制内嵌的迁移版本比对：

- 二进制内嵌的每个版本都必须已应用且 `success=true`；
- 数据库中存在二进制不认识的已应用版本（通常是新二进制已迁移、旧二进制仍在运行）视为二进制过旧；
- 内嵌版本在数据库中缺失或记录为失败同样视为不一致。

校验通过时日志输出已应用版本列表（`migration versions verified`，`applied=[...]`）。校验不一致时 `migrate` 以非 0 退出；启动路径直接失败退出，不会开始监听。错误信息包含内嵌版本、已应用版本列表及具体问题（如未知版本号）。若 `sqlx` 迁移执行本身失败（如 dirty/DDL 已存在），错误信息同样附带内嵌版本、`_sqlx_migrations` 已应用版本列表与失败版本列表（查询失败时标注不可用）。部署新迁移时先更新二进制，多副本使用包含同一批迁移的二进制。

### 行尾统一 LF 与迁移 checksum

`sqlx` 按迁移文件字节计算 SHA-384 checksum。仓库根 `.gitattributes` 统一文本文件（`*.sql`、`*.rs`、`*.toml`、`*.md`、`*.yml`、`*.yaml`、`*.json`、`*.sh` 与 `Dockerfile`）为 LF；Windows 上即使 `core.autocrlf=true`，checkout 后迁移文件仍是 LF 字节，与 Linux 一致，同一数据库可在不同平台间共享 checksum。

- 不要用 CRLF 保存或改写迁移文件，编辑器与格式化工具应保留 LF。
- 核对：`git ls-files --eol -- backend/migrations` 应显示 `i/lf w/lf attr/text eol=lf`。
- CI 的 Linux job 会检查 `backend/migrations/*.sql` 不含 CRLF，发现即失败。

### 本地开发库 checksum 基线重建（仅空库，需先备份）

行尾修复前在 Windows 上迁移过的本地开发库，`_sqlx_migrations` 记录的是 CRLF 字节的 checksum，与 LF 二进制不一致时会被判定为迁移被修改。仅当三张业务表均为空时可按下述流程重建基线；应用代码不会自动执行任何清空操作，真实库由维护者手工执行：

1. 确认三张业务表均为 0 行（任一非 0 立即停止）：

   ```sql
   SELECT (SELECT count(*) FROM admin_users) AS users,
          (SELECT count(*) FROM admin_sessions) AS sessions,
          (SELECT count(*) FROM audit_logs) AS audits;
   ```

2. 备份整个库（连接参数按本机实际环境调整）：

   ```bash
   pg_dump -Fc -h 127.0.0.1 -p 5432 -U postgres -d model-ferry -f model-ferry-backup.dump
   ```

3. 清空三张业务表与迁移记录表：

   ```sql
   DROP TABLE audit_logs, admin_sessions, admin_users, _sqlx_migrations CASCADE;
   ```

4. 在 LF 工作区重建二进制：`cargo clean -p mf-store`，然后 `cargo build -p mf-admin`。
5. 重新应用迁移：`mf-admin migrate`（或让服务以 `DB_AUTO_MIGRATE=true` 启动自动迁移）。
6. 验证：`_sqlx_migrations` 中 version 1/2/3 均 `success=true`，每条 `checksum` 与本机 LF 迁移文件的 SHA-384 一致；表注释 3/3、列注释 24/24（含 `admin_users.email` 中文注释）；启动服务后 `GET /readyz` 返回 200。任一步失败用备份恢复：`pg_restore --clean --if-exists -h 127.0.0.1 -p 5432 -U postgres -d model-ferry model-ferry-backup.dump`。

## 健康检查

- `GET /livez`：进程存活，不访问数据库。
- `GET /readyz`：检查 primary 与已配置的 replica（2s 超时），全部可用返回 200，否则返回 503 统一错误包。

```bash
curl -i http://127.0.0.1:8080/livez
curl -i http://127.0.0.1:8080/readyz
```

## 错误与请求 ID

所有错误返回 `{"error":{"code","message","request_id"}}`，未知路由返回 404、错误方法返回 405。请求 ID 统一为 `mf-` + 7 位小写字母/数字 + `-` + 6 位小写字母/数字（如 `mf-a1b2c34-d5e6f7`）；请求携带合法的 `x-request-id` 时原样回显，否则生成新 ID。后端 API 通过 Redis `SET NX`（无 TTL）与 `usage_requests` 校验、网关通过 Redis 7 天预占与 `usage_requests` 唯一约束校验并自动重试冲突，保证新生成的请求 ID 不重复；响应头、错误体、日志与审计使用同一 ID，历史 UUID 记录保持原样。

## 管理员认证 API

仅挂载在 admin 接口面 `/api/admin/v1/auth` 下；认证相关读写、会话校验和审计均通过 primary（`DbPools::writer()`），不使用只读副本。接口返回除登出外均为 JSON，错误统一使用上面的错误包并带 `request_id`。

### 凭证加密挑战与信封

所有携带密码的请求（登录、修改密码、管理员创建、重置密码）都必须先获取一次性挑战，再用浏览器 WebCrypto 加密，服务端不再接受明文密码字段。

```bash
curl -sS "$BASE_URL/api/admin/v1/auth/credential-challenge?purpose=login"
```

- `purpose` 必须为 `login`、`change_password`、`admin_create` 或 `admin_reset`，否则 `400 invalid_request`。
- 返回 `{challenge_id,key_id,algorithm:"RSA-OAEP-256+A256GCM",public_key_jwk,expires_at}`；挑战 TTL 120 秒，DB 只存 `challenge_id` 的 SHA-256 哈希，原子消费且跨副本共享。
- 请求体统一使用 `credential: {challenge_id,key_id,encrypted_key,iv,ciphertext}`（base64url）：客户端生成随机 AES-256-GCM key 与 12 字节 IV，加密操作 JSON（AAD = UTF-8 `challenge_id`），再用 RSA-OAEP-SHA256 公钥加密 AES key。
- 挑战过期/重放/未知、`key_id` 不匹配、密文篡改或解密失败统一返回 `400 invalid_request`；错误信息不区分原因，也不泄露账号是否存在。
- 明文 `password`/`current_password`/`new_password` 字段一律 `400 invalid_request`（即使同时携带合法 `credential`），没有明文回退。前端在非安全上下文（无 `crypto.subtle`）时提示错误且不提交请求。

### 登录

`POST /api/admin/v1/auth/login`，请求体 `{"identifier":"...","credential":{...}}`，加密明文为 `{"password":"..."}`。

```bash
curl -sS -X POST "$BASE_URL/api/admin/v1/auth/login" \
  -H 'Content-Type: application/json' \
  -d '{"identifier":"<username-or-email>","credential":{...}}'
```

- `identifier` 去除首尾空白后与 `username` 精确匹配，或不区分大小写匹配 `lower(email)`；解密后的 `password` 不得为空且 UTF-8 字节数不超过 1024。
- 成功返回 `200`：

```json
{
  "access_token": "<hs256-jwt>",
  "token_type": "Bearer",
  "expires_in": 28800,
  "user": {
    "id": "<uuid>",
    "username": "<username>",
    "email": "<stored-email>",
    "display_name": "<display-name>",
    "role": "super_admin"
  }
}
```

- 令牌为 HS256 JWT，claims 包含 `sub`、`jti`、`role`、`iat`、`exp`、`iss="model-ferry"`；`expires_in` 等于 `JWT_TTL_SECONDS`。登录成功在同一事务内插入 `admin_sessions`（`token_jti` 即 JWT `jti`、`expires_at=now+ttl`、`revoked_at=NULL`）并写入 `login_success` 审计。
- 参数缺失、空值、超长或非法 JSON 返回 `400 invalid_request`；未知账号或密码错误统一返回 `401 invalid_credentials`（相同文案，并对未知账号执行一次 Argon2 校验以降低时序差异）；凭证正确但账号状态非 `active` 返回 `403 account_disabled`。
- 登录成功/失败/登出均写入来源 IP（`audit_logs.ip_address`），`detail` 仅记录 `identifier` 与 `reason`（`unknown_account`、`bad_password` 或 `disabled`），`request_id` 与请求及响应头一致；任何日志、审计或错误响应都不会记录明文密码、密文、凭证私钥、JWT 密钥或完整令牌。

### 当前管理员

`GET /api/admin/v1/auth/me`，请求头 `Authorization: Bearer <access_token>`。

- 鉴权校验 HS256 签名、`iss`、`exp`（无时钟宽限），并要求 `admin_sessions` 中存在对应 `jti`、`revoked_at IS NULL`、`expires_at > now()`，账号状态仍为 `active` 且与令牌 `sub` 一致。
- 成功返回 `200`，正文为当前管理员：`{"id","username","email","display_name","role","status","created_at"}`，其中 `email` 保持存储时的大小写。
- 缺少或格式错误的 `Authorization`、签名伪造、JWT 过期、会话过期或已撤销、账号被禁用均返回 `401 unauthorized` 统一错误包，不泄露内部细节。

### 登出

`POST /api/admin/v1/auth/logout`，请求头 `Authorization: Bearer <access_token>`，无请求体。

- 成功返回 `204 No Content`，将当前会话的 `revoked_at` 设为 `now()` 并在同一事务内写入 `logout` 审计（关联 `actor_id`、`request_id`，不含令牌或密码）。
- 登出只撤销当前会话；同一管理员的另一个独立登录会话仍可访问 `/me`。已撤销或过期的令牌再次访问 `/me` 或重复登出均返回 `401 unauthorized`。

### 修改当前管理员密码

`POST /api/admin/v1/auth/change-password`，请求头 `Authorization: Bearer <access_token>`，请求体 `{"credential":{...}}`（purpose=`change_password`，加密明文 `{"current_password":"...","new_password":"..."}`），任意已登录管理员（包括内置 `admin` 修改默认密码）均可调用。

- `new_password` 至少 8 个字符、UTF-8 字节数不超过 1024 且不得与 `current_password` 相同；`current_password` 校验失败、两者相同或新密码过短/超长均返回 `400 invalid_request`。
- 成功返回 `204 No Content`：在同一事务内更新 Argon2id 密码哈希、清除 `password_must_change`、刷新 `password_changed_at`/`password_expires_at`（默认 30 天）、撤销该管理员全部会话（包括当前会话，修改后需重新登录）并写入 `admin_password_changed` 审计；审计与响应不含密码或哈希。
- 密码生命周期：管理员与租户账号密码默认 30 天到期，仅在剩余最后 5 天开始提醒（`reminder_due=true`）；`/auth/login` 与 `/auth/me` 的 `user.password_expiry` 返回 `{expires_at, days_remaining, expired, reminder_due, must_change, change_required}`。密码过期或 `must_change=true` 时仍允许登录以完成改密，前端在过期/临时密码时弹出修改密码框；普通到期提醒只通过顶栏消息铃铛红点及弹层展示，不显示页面横幅。修改密码后到期时间重新计算，且前端清理登录状态并跳转重新登录。迁移 `0058_password_lifecycle.sql` 为存量账号按迁移时间给予 30 天有效期。

### 管理员账号管理（仅 super_admin）

`/api/admin/v1/admin-users` 下所有接口要求已登录且 `role=super_admin`：未登录返回 `401 unauthorized`，普通 `admin` 返回 `403 forbidden`。内置账号以 `username` 精确等于 `admin` 识别，**列表永不返回该账号，编辑或重置密码以它为目标的请求一律返回 `404 not_found`**；接口使用 primary（读写一致），不返回 `password_hash`。

- **列表** `GET /api/admin/v1/admin-users?page=1&page_size=20&keyword=...`
  - `page` 默认 1 且必须 ≥1，`page_size` 默认 20 且必须在 1~100 之间，越界或非法返回 `400 invalid_request`；按 `created_at DESC, id ASC` 稳定排序。
  - `keyword` 对 `username`、`email`、`display_name` 做不区分大小写的模糊匹配，并始终排除内置 `admin`。
  - 返回 `200`：`{"items":[{"id","username","email","display_name","role","status","created_at","updated_at"}],"total","page","page_size"}`。
- **创建** `POST /api/admin/v1/admin-users`，请求体 `{"username","email","display_name","role","credential":{...}}`（purpose=`admin_create`，加密明文 `{"password":"..."}`）。
  - 校验：`username` 3~64 位且仅含字母数字与 `._-`；`email` 满足 `^\S+@\S+$` 且原样保留大小写；`display_name` 非空白且 ≤64；`password` 至少 8 个字符且 UTF-8 字节数不超过 1024；`role` 为 `admin` 或 `super_admin`。不满足或保留用户名精确为 `admin` 返回 `400 invalid_request`。
  - `username` 唯一，`lower(email)` 唯一（大小写不敏感）；重复返回 `409 conflict`，并覆盖并发唯一键冲突。密码以 Argon2id 哈希保存。
  - 成功返回 `201` 与不含哈希的管理员对象；同事务写 `admin_user_created` 审计（仅记录目标 `username`/`role`，不含密码/哈希/令牌）。
- **编辑/启停** `PATCH /api/admin/v1/admin-users/{id}`，请求体可含 `display_name`、`email`、`role`、`status`（`active` 或 `disabled`）中的任意字段。
  - 无任何可识别字段或字段非法返回 `400 invalid_request`；目标不存在或为内置 `admin` 返回 `404 not_found`；不能修改自己的 `role` 或 `status`，否则返回 `400 cannot_modify_self`；`email` 与其他账号冲突返回 `409 conflict`。
  - `status=disabled` 时同事务撤销目标全部管理员会话；重新启用不会恢复停用前已撤销的旧令牌。
  - 成功返回 `200` 与更新后对象（显式刷新 `updated_at`），同事务写 `admin_user_updated` 审计（记录变更字段名，不含密码）。
- **重置密码** `POST /api/admin/v1/admin-users/{id}/reset-password`，请求体 `{"credential":{...}}`（purpose=`admin_reset`，加密明文 `{"new_password":"..."}`）。
  - 新密码不足 8 个字符或 UTF-8 字节数超过 1024 返回 `400 invalid_request`；目标不存在或为内置 `admin` 返回 `404 not_found`。
  - 成功返回 `204 No Content`：同事务更新 Argon2id 哈希并将 `password_must_change` 设为 `true`（刷新 30 天到期时间）、将目标全部会话标记为 `revoked_at=now()` 并写入 `admin_password_reset` 审计；目标旧令牌立即失效，审计不含密码/哈希。

### 租户 / 用户 / 钱包（任意 active 管理员）

`/api/admin/v1/tenants`、`/api/admin/v1/users`、`/api/admin/v1/wallets` 使用 Bearer 管理员会话，**任意 active 管理员（`admin` 或 `super_admin`）**均可访问；未登录返回 `401 unauthorized`。列表统一返回 `{"items","total","page","page_size"}`，`page` 默认 1、`page_size` 默认 20 且上限 100，按 `created_at DESC, id DESC` 排序。请求体使用 `deny_unknown_fields`，未知字段返回 `400 invalid_request`。

- **租户**：`GET /tenants`（`keyword` 匹配 name/slug，`status` 过滤）、`GET/PATCH/DELETE /tenants/{id}`、`GET /tenants/{id}/disabled-users`（该租户 `status='disabled'` 用户，`tenant_disabled` 在前、`manual` 在后，再按邮箱）。建租户 + 零余额钱包的服务函数保留供门户注册复用，但管理端不再提供 `POST /tenants`（返回 405）。`PATCH /tenants/{id}` 的 `status` 实际变更时同事务处理成员：`active→disabled` 将该租户全部 `active` 用户置 `disabled` 且 `disabled_reason='tenant_disabled'`（原本手动禁用者不覆盖）；`disabled→active` 可带 `restore_user_ids`，先校验 id 全部属于该租户（否则 `400 invalid_request` 并回滚），仅将所选且当前 `disabled` 的用户恢复为 `active` 并清空原因；未提供或空数组不恢复，同状态变更不级联/不恢复。`contact_email`/`contact_phone` 省略保持原值、显式 `null` 清空、非空字符串更新（空串或非法格式返回 `400 invalid_request`）。删除守卫：存在用户、存在账本记录、或钱包 `balance`/`frozen` 非零时返回 `409 conflict`，否则事务内先删钱包再删租户并返回 204。
- **用户**：C 端租户用户，与管理端 `admin_users` 隔离；租户由门户开放注册创建，成员由租户 owner 邀请注册，管理端不再创建用户（`POST /users` 返回 405）。`GET /users`（`tenant_id`/`status`/`keyword`，items 带 `tenant_name`、`role`、`registered_via`、`status`、`disabled_reason`、`registered_at`、`last_login_at`）、`GET /users/{id}`、`DELETE /users/{id}`（前端不暴露；被 `quota_ledger.user_id` 引用时返回 `409 conflict`）。`PATCH /users/{id}` 仅接受 `{"status":"active|disabled"}`，携带其它字段（如 `email`、`display_name`、`tenant_id`）返回 `400 invalid_request`；手动禁用写 `disabled_reason='manual'`，启用清空原因。**重置租户管理员密码** `POST /users/{id}/reset-password`（需 `user:manage`，目标必须是未移除的 `role=owner`，否则 `400 invalid_request`）：生成 16 位临时密码并设置 `password_must_change=true`、撤销该用户全部门户会话、同事务写 `tenant_owner_password_reset` 审计并发送重置邮件（含临时密码与 `PORTAL_PUBLIC_URL` 登录入口）；成功 `204`，邮件失败回滚并返回 `500 internal_error`；前端在租户管理树 owner 行提供「重置密码」确认操作。
- **钱包 / 账本（读取）**：`GET /wallets`（`tenant_id`/`currency` 过滤）、`GET /tenants/{id}/wallet`、`GET /tenants/{id}/wallet/ledger`（`created_at DESC, id DESC` 分页）；余额写入仅通过充值审核与手动调账（见下文「充值审核与调账」）。
- **账本追加**：`modules/wallets/ledger.rs::append_entry(tx, entry)` 是钱包余额的唯一写入路径：钱包行 `FOR UPDATE` 锁定后，先 `INSERT quota_ledger ... ON CONFLICT (idempotency_key) DO NOTHING`，幂等命中不重复入账、返回既有账本行与当前钱包；成功插入才 `UPDATE wallets` 加余额、`version + 1`、刷新 `updated_at` 并回填 `balance_after`。`amount` 不可为 0，任意时刻满足 `wallets.balance = SUM(quota_ledger.amount)`（按钱包）。REQ-008 充值审核/调账复用此函数。
- **审计**：写接口在同一事务写 `audit_logs`：`tenant_created/tenant_updated/tenant_deleted/tenant_disabled/tenant_enabled/users_restored`、`user_created/user_updated/user_deleted`，`target_type` 为 `tenant`/`user`，含 `request_id` 与来源 `ip_address`；级联/恢复 detail 记录 `cascaded_users`、`user_ids`、`restored`，`user_updated` 记录 `disabled_reason`，不含敏感信息。

## 门户 API（`/api/portal/v1`）

门户面由租户用户使用，与管理端账号/会话完全隔离：admin JWT（`role=admin|super_admin`）调用门户接口返回 `401 unauthorized`，门户 JWT（`role=owner|member`）调用管理端接口同样返回 `401 unauthorized`。门户令牌沿用 `JWT_SECRET`（HS256、`iss=model-ferry`），会话落在 `portal_sessions`。已认证端点的 401/403 语义：令牌缺失/无效、jti 无会话、会话已撤销或过期 → `401 unauthorized`；会话有效但用户被禁用 → `403 account_disabled`；会话有效但租户被禁用 → `403 forbidden`；`POST /auth/logout` 允许被禁用的用户撤销自身会话。

公开端点（无需令牌）：

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/portal/v1/auth/credential-challenge?purpose=tenant_register\|member_register\|portal_login` | 一次性凭证挑战（仅门户 3 个 purpose） |
| POST | `/api/portal/v1/auth/email-verification/send` | 发送邮箱验证码：`{purpose:"tenant_register",email}`、`{purpose:"member_register",token}` 或 `{purpose:"portal_login",email}`；验证码 10 分钟有效、60 秒重发冷却、每邮箱每小时最多 5 次；dev/test 未配置 SMTP 时不发邮件，只写入 `email_verification_codes` 并在响应返回 `dev_code`（同时写日志），prod 通过 SMTP 发送 HTML 邮件且不返回验证码；`portal_login` 对不存在/停用的账号也返回统一成功响应，不泄露账号状态 |
| POST | `/api/portal/v1/auth/register/tenant` | 开放注册租户：必须携带 `email_code`（先调用发码端点）；门户注册页只采集账号字段，公司名称/标识/联系人邮箱/联系电话通过 API 兼容可选传入，未提供公司名称时租户名称直接使用 slug（缺省 slug 为 `t-` + 8 位小写字母数字，冲突重试 3 次），登录后由 owner 在门户「个人中心」通过 `PUT /tenant/profile` 维护；单事务创建租户 + 零余额钱包 + `role=owner` 用户；`201 {tenant_id,user_id}`，不自动登录 |
| GET | `/api/portal/v1/auth/registration-info?token=...` | 成员邀请信息 `{type:"member_invite",tenant_name,email,expires_at,registration_enabled}`；未知/已用/撤销/过期统一 `400 invalid_request` |
| GET | `/api/portal/v1/auth/public-config` | 无鉴权公共配置 `{platform_name,registration_enabled,invite_enabled,recharge_account_name,recharge_bank_name,recharge_account_number,recharge_instructions}`，供注册/登录/充值页面在提交前展示开关与收款信息 |
| POST | `/api/portal/v1/auth/register/member` | 原子消费邀请并创建 `role=member` 用户；必须携带绑定邀请邮箱的 `email_code`；邮箱必须与邀请绑定一致；`201 {tenant_id,user_id}` |
| POST | `/api/portal/v1/auth/login` | 密码登录：校验 Argon2id `password_hash`，签发门户 JWT、写 `portal_sessions` 并更新 `last_login_at` |
| POST | `/api/portal/v1/auth/login/email-code` | 邮箱验证码登录：`{email,email_code}`；消费 `portal_login` 用途验证码后签发门户 JWT，响应结构与密码登录一致；错误/过期/重放返回 `400 invalid_verification_code` |
| POST | `/api/portal/v1/tenant/members/{id}/reset-password` | 仅 owner：为同租户未移除成员生成 16 位临时密码并设置 `password_must_change=true`、撤销其全部门户会话、发送含临时密码与门户登录链接的邮件；成功 `204`，邮件失败回滚并返回 `502 email_delivery_failed`；写 `member_password_reset` 审计 |

需要门户令牌（`Authorization: Bearer <token>`）：

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/portal/v1/auth/me` | 当前用户与租户信息；tenant 含 `contact_email`、`contact_phone` |
| POST | `/api/portal/v1/auth/logout` | 撤销当前会话，`204` |
| PUT | `/api/portal/v1/tenant/profile` | owner 维护公司信息 `{name,slug,contact_email?,contact_phone?}`（空/省略表示清空可选字段）；普通成员 `403 forbidden`；slug 冲突 `409 conflict`；同事务写审计 `tenant_profile_updated` |
| GET | `/api/portal/v1/tenant/members` | 本租户成员分页列表（仅 owner），items 含 `disabled_reason` |
| POST | `/api/portal/v1/tenant/member-invites` | owner 邀请未注册邮箱（默认 7 天，3600~2592000 秒），`201 {id,email,token,url,expires_at}`；token 仅在本次响应返回 |
| GET | `/api/portal/v1/tenant/member-invites` | 邀请记录分页（不含 token，仅 owner） |
| DELETE | `/api/portal/v1/tenant/member-invites/{id}` | 撤销 pending/expired 邀请 `204`；accepted 返回 `409 conflict` |

- 非 owner 调用成员/邀请接口返回 `403 forbidden`；邮箱已注册（任意租户）或同租户已有未过期 pending 邀请时创建邀请返回 `409 conflict`。
- 邀请 token 为 32 字节随机数的 base64url，数据库只存 SHA-256；成员注册使用 `UPDATE ... WHERE status='pending' AND expires_at > now() AND lower(email)=lower($1)` 原子消费，重放/过期/撤销/邮箱不匹配统一 `400 invalid_request`。
- 公开端点按来源 IP 做 60 秒内存滑窗限流：`credential-challenge`、`registration-info`、`register/tenant`、`register/member` 合计 30 次/分钟/IP，`email-verification/send` 10 次/分钟/IP，`login` 10 次/分钟/IP，超限返回 `429 too_many_requests`；窗口过后自动恢复。限流状态在进程内，多副本部署时为每副本独立计数，生产环境仍应由网关/Ingress 提供全局限流兜底。
- 邮箱验证码按用途（`tenant_register`/`member_register`/`portal_login`）与邮箱绑定，成员注册还绑定邀请 id；验证码明文保存在 `email_verification_codes.code`，便于本地调试直接查看；10 分钟过期、60 秒重发冷却、每小时最多 5 条、单码最多 5 次尝试，错误/过期/用途不符统一 `400 invalid_verification_code`。dev/test 未配置 SMTP 时不发邮件，只落库并通过发码响应返回 `dev_code`；prod 通过 SMTP 投递 HTML 模板（含纯文本兜底与内嵌 Logo）且不返回验证码。成员邀请验证码邮件包含 `{PORTAL_PUBLIC_URL}/register?token=...` 邀请链接。SMTP 投递失败返回 `502 email_delivery_failed` 并删除该条记录以便重试。
- 门户登录/`/auth/me` 的 `user.password_expiry` 返回密码生命周期状态（默认 30 天有效、剩余最后 5 天提醒、重置后 `must_change=true`）；门户顶栏与运营管理端同位置提供消息铃铛，有提醒时显示红点，点击弹层显示到期信息与「修改密码」入口，不再显示页面横幅；过期/临时密码时自动弹出修改密码框。门户修改密码后撤销该用户全部会话，前端清理登录状态并跳转重新登录。
- 邮件模板：`password_reset` 为管理员/租户管理员重置密码后的登录密码重置通知（含临时密码、立即改密提示与门户登录入口）；运维验证可用 `mf-admin send-test-password-reset-email <email>` 发送带「测试邮件」标记的模板测试邮件且不修改任何账号。
- 门户写操作审计：`tenant_registered`、`tenant_profile_updated`、`portal_user_registered`、`member_invite_created`、`member_invite_revoked`、`member_invite_accepted`、`member_password_reset`、`portal_login_success`、`portal_login_failed`、`portal_logout`，均带 `request_id` 与来源 `ip_address`，`detail` 不含 token 原文、密码、验证码或密文。

## 充值审核与调账（REQ-008）

线下转账充值：租户用户在门户提交充值申请（含凭证附件），管理员在后台核对后审核入账或驳回，并可按需手动调账。迁移 `0009_recharge_orders.sql` 新增 `recharge_orders`（`amount > 0`、`status IN ('pending','approved','rejected')`、租户/提交人/审核人外键、三个索引）与 `recharge_attachments`（`order_id` 级联外键、`content bytea`、索引），全部表/列带中文注释；`0001~0008` 未改动。

金额一律为最小货币单位整数（分）：`0 < amount ≤ 1_000_000_000_000`；`transfer_ref` 1~128 字符（trim 后非空）；`remark` ≤500；单个申请最多 3 个附件，每个解码后 ≤2 MiB，类型仅 `image/png`、`image/jpeg`、`image/webp`、`application/pdf`（也接受 `png`/`jpeg`/`webp`/`pdf` 简写并归一化）；附件以 base64 上传、存 PG `bytea`，不引入对象存储。

门户端点（`PortalAuth`，owner/member 均可提交；owner 可见本租户全部，member 仅本人提交的，越权统一 `404 not_found`）：

| 方法 | 路径 | 说明 |
|------|------|------|
| POST | `/api/portal/v1/recharge-orders` | 提交充值申请 `{amount,transfer_ref,remark?,attachments?:[{file_name,content_type,content_base64}]}`，`201` |
| GET | `/api/portal/v1/recharge-orders?status&page&page_size` | 本人/本租户申请分页，items 不含附件内容 |
| GET | `/api/portal/v1/recharge-orders/{id}` | 详情 + 附件元数据 `{id,file_name,content_type,size_bytes}` |
| GET | `/api/portal/v1/recharge-orders/{id}/attachments/{attachment_id}` | 附件原始字节（`Content-Type` 原类型，`Content-Disposition: attachment`，RFC 5987 文件名） |

管理端点（`AdminAuth`，任意 active 管理员）：

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/admin/v1/recharge-orders?status&tenant_id&keyword&page&page_size` | 列表；`keyword` 模糊匹配 `transfer_ref`、租户名、提交人邮箱；items 含 `tenant_name`/`submitted_by_email` |
| GET | `/api/admin/v1/recharge-orders/{id}` | 详情 + 附件元数据 |
| GET | `/api/admin/v1/recharge-orders/{id}/attachments/{attachment_id}` | 附件下载（同上响应头） |
| POST | `/api/admin/v1/recharge-orders/{id}/approve` | 审核通过 `{review_remark?}`；订单行锁 + 钱包入账同事务，返回 `{order,wallet:{balance,version}}`；非 `pending` 或重复审核 `409 conflict` |
| POST | `/api/admin/v1/recharge-orders/{id}/reject` | 驳回 `{review_remark}`（1~500 必填）；非 `pending` `409 conflict`；不动钱包 |
| POST | `/api/admin/v1/tenants/{id}/wallet/adjust` | 手动调账 `{amount,reason,idempotency_key?}`；`amount != 0`、`reason` 1~500、可省略幂等键时生成 `adjust:{uuid}`；扣减后余额不得为负（否则 `409 conflict`）；租户/钱包不存在 `404` |

- 审核通过写 `quota_ledger(kind='recharge_approve', amount=+amount, ref_id=order_id, idempotency_key='recharge:{order_id}')`；重复幂等键不会重复入账。调账写 `kind='adjust'`，`ref_id` 与幂等键相同；提供 `idempotency_key` 时重复请求返回既有账本行（`200`）且不重复审计；管理端调账弹窗每次会话自动生成 UUID 幂等键并在重试时复用。门户订单列表/详情返回用户 `remark`，充值页展示 `public-config` 的收款账户信息与备注。
- 钱包写入只经 `modules/wallets/ledger.rs::append_entry`；审核与调账均在单个事务内完成订单/钱包/账本/审计，保持 `wallets.balance = SUM(quota_ledger.amount)`。
- 审计动作：`recharge_submitted`（portal）、`recharge_approved`、`recharge_rejected`（`target_type='recharge_order'`）、`wallet_adjusted`（`target_type='wallet'`），均带 `request_id` 与来源 `ip_address`；`detail` 不含附件内容。
- 附件下载需鉴权并流式返回 PG 中的字节；附件元数据可公开给有权限的调用方，但内容不进入列表、审计或日志。
- 邮件通知：门户提交充值申请后向启用状态的管理员发送待审核提醒；审核通过/驳回后向申请人邮箱发送结果通知（驳回含原因），发送失败仅记录日志，不影响业务事务。
- 请求体上限：充值提交路由局部放宽到 12 MiB（3 个附件 × 2 MiB 解码后经 base64 膨胀 ≈8 MiB 加 JSON 开销），单文件解码后仍受 2 MiB 校验；其它路由保持 axum 默认 2 MiB。

## 租户 API Key（REQ-019）

虚拟 API Key 归属租户（`tenant_id`），`created_by` 记录创建者；迁移 `0010_virtual_keys.sql` 新增 `virtual_keys`（`tenant_id`/`created_by`/`assigned_user_id` 外键、`key_hash bytea UNIQUE`、`status IN ('active','disabled')`、`disabled_at`/`last_used_at`、`(tenant_id, created_at DESC)`/`(created_by)`/`(assigned_user_id)` 索引），全部表/列带中文注释；`0001~0009` 未改动，不建 usage 表。

- Key 格式：`sk-mf-` + 32 随机字节的 base64url 无填充（共 49 字符）；`key_prefix` 为前 12 字符（如 `sk-mf-AbCdEf`）仅用于展示；库中保存完整密钥的 SHA-256 哈希（32 字节，唯一）及迁移 `0042_virtual_key_ciphertext.sql` 新增的 AES-256-GCM 密文 `key_ciphertext`（仅新 Key 可回填）。创建响应返回一次明文；已有 `secret_available=true` 的 Key 可通过 `GET /api/portal/v1/keys/{id}/secret` 按需取回并写审计 `virtual_key_secret_revealed`，列表/详情/审计/日志仍不含明文或哈希。
- 每租户上限 100；创建在事务内以 `SELECT id FROM tenants WHERE id=$1 FOR UPDATE` 串行化同租户创建后计数，超限 `409 conflict`。
- 状态变更：`disabled` 且原为 `active` 时写 `disabled_at=now()`；恢复 `active` 清空；`updated_at` 显式刷新。
- `assigned_user_id` 必须属于同一租户（否则 `400 invalid_request`）；仅 owner 可分配，member 创建时携带（含 null）→ `400`，更新时携带 → `403 forbidden`。

门户端点（`PortalAuth`，owner/member）：

| 方法 | 路径 | 说明 |
|------|------|------|
| POST | `/api/portal/v1/keys` | 创建 `{name, assigned_user_id?}`，`201` 返回 `{id,name,key,key_prefix,status,tenant_id,created_by,assigned_user_id,created_at}`；`key` 仅此一次 |
| GET | `/api/portal/v1/keys?status&page&page_size&keyword` | owner 本租户全部；member 仅 `created_by=me OR assigned_user_id=me`；keyword 模糊匹配 name/key_prefix |
| GET | `/api/portal/v1/keys/{id}` | `{key: KeySummary}`；不可见或跨租户 `404 not_found` |
| GET | `/api/portal/v1/keys/{id}/secret` | 返回 `{id,key}`（`Cache-Control: no-store`），仅 owner/创建者/被分配者可见并写审计；旧 Key 返回 `409 key_secret_unavailable` |
| PATCH | `/api/portal/v1/keys/{id}` | `{name?, status?, assigned_user_id?: uuid\|null}`；owner 任意字段；member 仅自己创建且仅 name/status，携带 assigned → `403`；可见但非自己创建 → `403`；不可见 → `404`；空/未知字段 `400` |
| DELETE | `/api/portal/v1/keys/{id}` | owner 任意本租户；member 仅自己创建；可见无权 `403`、不可见 `404`；`204` |

管理端点（`AdminAuth`，任意 active 管理员；只读 + 启停，无创建/删除/分配/改名）：

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/admin/v1/tenants/{id}/keys?status&page&page_size` | 同 `KeySummary` 列表；租户不存在 `404` |
| PATCH | `/api/admin/v1/tenants/{id}/keys/{key_id}` | `{status}`（必填 active/disabled）；key 不属于该租户或不存在 `404`；返回更新后 `KeySummary` |

- `KeySummary{id,name,key_prefix,status,created_by,created_by_name,assigned_user_id,assigned_user_name,last_used_at,created_at,updated_at}`（JOIN users 取创建者/分配对象显示名；永不返回 secret/key_hash）。
- 权限矩阵：owner 可创建（可分配同租户用户/空）、查看全部、改名/启停/分配/取消分配/删除任意本租户 Key；member 可创建（不可分配）、可见 `created_by=me OR assigned_user_id=me`、仅可对自己创建的 Key 改名/启停/删除（不可分配）；可见但非自己创建 → `403 forbidden`；不可见/跨租户 → `404 not_found`。
- 审计：`virtual_key_created`（name/key_prefix/assigned_user_id）、`virtual_key_updated`（changed_fields/name/status/assigned_user_id，admin 为 operator admin）、`virtual_key_deleted`（name/key_prefix），`target_type='virtual_key'`，带 `request_id` 与来源 `ip_address`；绝不含 key 明文或哈希。

## 供应商、渠道与渠道密钥池（REQ-009）

迁移 `0011_providers_channels.sql` 新增 `providers`、`channels`、`channel_keys` 三表（外键、`status`/`weight` CHECK、`code` 唯一与 `(provider_id,lower(name))`/`(channel_id,lower(label))` 唯一索引、中文注释）；`0019_drop_channel_key_priority_group.sql` 移除 `channel_keys.priority_group`（`0011` 未改动）；`0001~0010` 未改动。后端模块为 `modules/providers` 与 `modules/channels`（含 `crypto.rs` 与 `keys.rs`），路由挂载在 `/api/admin/v1`，均要求任意 active 管理员。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET/POST | `/api/admin/v1/providers` | 分页列表 `{items,total,page,page_size}`（含 `channel_count`、`auth_config`）；创建 `{code,name,status?,remark?,auth_config?}`，`code` 唯一且创建后不可改，`auth_config` 缺省 `bearer + Authorization + "Bearer "` |
| GET/PATCH/DELETE | `/api/admin/v1/providers/{id}` | 详情含 `auth_config`；PATCH `{name?,status?,remark?,auth_config?}`（`auth_config` 整体替换，缺省不改）；被渠道引用删除 `409 conflict` |
| GET/POST | `/api/admin/v1/channels` | `?provider_id&status&keyword&page&page_size`；创建 `{provider_id,name,base_url,weight?,status?,remark?,auth_config?,initial_secret?}`，`auth_config` 缺省复制供应商完整模板，供应商不存在 `400`，同供应商 `lower(name)` 冲突 `409` |
| GET/PATCH/DELETE | `/api/admin/v1/channels/{id}` | 详情含 `auth_config`/`key_count`；PATCH 全部字段可选（`auth_config` 整体替换）；`base_url` 必须 `http://`/`https://` 且 ≤255、`weight 0..1000`；有密钥删除 `409` |
| GET/POST | `/api/admin/v1/channels/{id}/keys` | 列表（仅 `secret_last4`，可按 `status` 过滤）；创建 `{label,secret,weight?,status?,expires_at?}`，`secret` 8..512 字符 |
| PATCH/DELETE | `/api/admin/v1/channels/{id}/keys/{key_id}` | PATCH 可轮换 `secret`、`expires_at` 显式 `null` 清空；同渠道 `lower(label)` 冲突 `409`；跨渠道 `404` |
| POST | `/api/admin/v1/channels/{id}/test` | 真实连通性探测：使用首个 active 未过期密钥解密后按认证配置 GET 上游 models 列表接口（`{base_url}/models`，保留 base_url 已有路径版本前缀；5s 超时，最多 1 次重定向），返回 `{channel_id,status:"ok"|"auth_failed"|"unreachable"|"no_key",http_status,latency_ms,message}`，不返回密钥 |

- 渠道密钥仅以 AES-256-GCM 密文存储，格式 `v1:` + base64(随机 12 字节 nonce || ciphertext+tag)；API/列表/审计/日志只返回 `secret_last4`，永不含明文或密文。加密密钥来自 `CHANNEL_SECRET_KEY`（prod 必填，dev/test 可由 `JWT_SECRET` 派生），轮换后需重录 secret（见上文环境变量说明）。
- 审计动作 `provider_*`、`channel_*`、`channel_key_*`（各 created/updated/deleted，共 9 个），`target_type` 分别为 `provider`/`channel`/`channel_key`，全部带 `request_id` 与 `ip_address`，`detail` 不含 secret/ciphertext。
- 渠道密钥过期提醒（REQ-021）：后台每 `CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS` 扫描 `status=active` 密钥与 `status=active` 渠道中 `expires_at` 落在 `(now, now + CHANNEL_KEY_EXPIRY_REMIND_DAYS 天]` 的密钥，排除 `channel_key_expiry_reminders` 已提醒的 `(key_id, expires_at)`；收件人为全部 `admin_users.status='active'` 管理员邮箱（去重、忽略空值），多个密钥合并为一封邮件的 To 列表；邮件仅含渠道名、密钥标签、末 4 位、到期时间与剩余天数，不含明文/密文密钥或 SMTP 凭据。发送成功后才写入去重记录，失败仅记日志（后台）或非 0 退出（`notify-expiry`）供下次重试；`expires_at` 变更后可重新提醒，删除密钥级联清理提醒记录。

### 渠道认证配置（REQ-020 / REQ-027）

迁移 `0018_channel_auth_config.sql` 为 `providers` 与 `channels` 各增加 6 列：`auth_type text NOT NULL DEFAULT 'none' CHECK (none|bearer|api_key_header|query)`、`auth_header_name`、`auth_value_prefix`、`auth_query_name`、`extra_headers jsonb NOT NULL DEFAULT '[]'`、`extra_query jsonb NOT NULL DEFAULT '[]'`；迁移 `0020_drop_auth_query_default_authorization.sql` 删除 `auth_query_name`/`extra_query`、将既有 `auth_type='query'` 行回退为 `none` 并清空 Header/前缀、把 CHECK 收敛为 `none|bearer|api_key_header`，同时将 `providers`/`channels` 的列默认值改为 `auth_type='bearer'`、`auth_header_name='Authorization'`、`auth_value_prefix='Bearer '`，并回填既有 `bearer` 空 Header 行为 `Authorization` / `Bearer `；`0001~0019` 未改动。

认证配置响应/请求体统一为 `auth_config: {auth_type, auth_header_name, auth_value_prefix, extra_headers:[{name,value}]}`；`auth_query_name`/`extra_query` 不再接受/返回（`deny_unknown_fields`，命中返回 `400 invalid_request`），`auth_type` 仅允许 `none`/`bearer`/`api_key_header`。供应商保存默认模板，创建未传 `auth_config` 时为 `bearer + Authorization + "Bearer " + []`；`POST /channels` 未传 `auth_config` 时复制供应商完整模板保存为渠道快照，显式传入则使用渠道值；渠道列表行「认证配置」操作通过 `PATCH /channels/{id}` 的整体替换 `auth_config` 持久化。运行期不做隐式供应商回退，后续修改供应商默认值不影响既有渠道。

校验（失败统一 `400 invalid_request`）：`bearer` 的 Header 缺失/空白规范化为 `Authorization`，`auth_value_prefix` 缺省 `"Bearer "` 且显式空字符串保留；`api_key_header` 必须提供 1~100 字符的 HTTP token 字符集 Header 名（前缀缺省空）；`none` 清空 Header 与前缀；`auth_value_prefix` ≤64 字符且不含 CR/LF；`extra_headers` ≤20 项、`name` 1~100、`value` 1~500、同列表 `name` 不区分大小写唯一且不含控制字符。

`POST /channels` 可选 `initial_secret`（trim 后 8~512 字符）：与渠道同事务写入 `channel_keys`（`label=default`、`weight=1`、`status=active`，AES-256-GCM 加密并记录 `secret_last4`），审计 `channel_created` + `channel_key_created`；任一校验或写入失败整体回滚，非法 `initial_secret` 返回 `400` 且不创建渠道。响应 `key_count=1`；`initial_secret` 不进入渠道摘要，任何响应/审计/日志均无 secret 明文。

## 模型、路由、价格与分组（REQ-010）

迁移 `0012_models_routes_prices.sql` 新增 `model_aliases`、`route_targets`、`model_prices`、`groups` 四表（`lower(name)` 唯一索引、`route_targets` 的 `(alias_id, channel_id, lower(upstream_model))` 唯一索引与 alias/channel 外键、priority/weight/status/currency 与价格非负 CHECK、二级索引、中文注释）；`0001~0011` 未改动，不建 usage 表。REQ-052 迁移 `0039_route_targets_drop_transform_capabilities.sql` 已删除 `route_targets` 原有的 `transform`/`capabilities` 列；变换方式由网关按入口协议是否在路由 `protocols` 中自动推导（在则透传，否则取首个已实现上游协议翻译），能力由模型级能力字段决定。后端模块为 `modules/models`、`modules/route_targets`、`modules/prices`、`modules/groups`，路由挂载在 `/api/admin/v1`，均要求任意 active 管理员（admin JWT），portal token 与无 token 一律 `401`。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET/POST | `/api/admin/v1/models` | 分页列表 `{items,total,page,page_size}`（`?keyword&status&page&page_size`，keyword 匹配 name/owned_by，items 含 `target_count`）；创建 `{name,owned_by?,description?,status?}`，`lower(name)` 冲突 `409` |
| GET/PATCH/DELETE | `/api/admin/v1/models/{id}` | 详情；PATCH `{name?,owned_by?,description?,status?}`（空 body `400`）；存在路由目标或价格行删除 `409 conflict` |
| GET/POST | `/api/admin/v1/models/{id}/targets` | 列表 `{items}`（含 `version_id`/`version`/`channel_name`/`provider_code`/`channel_status`/`protocols`，按 priority 升序；别名不存在 `404`）；创建 `{channel_id,upstream_model,version_id?,priority?,weight?,protocols?}`，别名/渠道不存在或不合法 `400`，旧字段 `transform`/`capabilities` 返回 `400`，同版本+渠道+小写上游模型冲突 `409`；同一模型版本可创建多条不同渠道/优先级的路由目标 |
| PATCH/DELETE | `/api/admin/v1/models/{id}/targets/{target_id}` | PATCH 全部字段可选（空 body `400`）；跨别名或不存在 `404`；DELETE `204`/`404` |
| PUT | `/api/admin/v1/models/{id}/targets/batch` | 原子批量替换目标集合：`{version_id?,targets:[{id?,channel_id,upstream_model,priority,weight,protocols,normalize_targets?}]}`，单事务锁版本目标后按差量删除/更新/创建并写审计，返回 `{items}`；缺省 `version_id` 为当前生效版本 |
| GET/POST | `/api/admin/v1/prices` | 分页列表（`?keyword&page&page_size`，keyword 匹配别名名/币种，items 含 `alias_name`）；创建 `{alias_id,currency?,sale_*,cost_*,per_request?,tiers?}`，别名不存在 `400`、同别名重复 `409` |
| GET/PATCH/DELETE | `/api/admin/v1/prices/{id}` | 详情；PATCH 部分字段（空 body `400`）；删除 `204`/`404` |
| GET/POST | `/api/admin/v1/groups` | 分页列表（`?keyword&status&page&page_size`）；创建 `{name,multiplier_bp,description?,status?}`，`lower(name)` 冲突 `409` |
| GET/PATCH/DELETE | `/api/admin/v1/groups/{id}` | 详情；PATCH 部分字段（空 body `400`）；删除 `204`/`404` |

- 校验：模型名/上游模型名 trim 后 1~128 字符，仅 `[A-Za-z0-9._:/-]`；`priority` 0~1000（默认 100，**数值升序 = 高优先级**）、`weight` 0~1000（默认 1）、`protocols` 有序非空协议白名单子集（默认 `["openai_chat"]`）；路由目标请求/响应已移除 `transform`/`capabilities`（旧字段在 `deny_unknown_fields` 下返回 `400`）；`currency` 3 位大写字母（默认 `USD`）。
- 价格单位：全部整数微货币单位（1e-6 货币）——`sale_*_per_million`/`cost_*_per_million` 为每百万 token，`per_request` 为每次请求固定费；范围 0~1_000_000_000_000（如 `2500000` = 2.5 单位/百万 token）。`tiers` 为 JSON 数组（≤10 项，项为对象且值为 string/number/bool），MVP 仅存储与校验结构。
- 分组：`multiplier_bp` 为万分比整数，`10000 = 1.0×`，范围 1~100000。
- 审计：`model_alias_*`/`route_target_*`/`model_price_*`/`group_*`（各 created/updated/deleted，共 12 个），`target_type` 分别为 `model_alias`/`route_target`/`model_price`/`group`，全部带 `request_id` 与来源 `ip_address`，`detail` 含关键字段摘要与 `changed_fields`。

## 用量日志、仪表盘与报表（REQ-011）

迁移 `0013_usage_logs.sql` 新增 `usage_requests`（一次请求一行，`request_id` UNIQUE、`tenant_id` 外键；key/channel/user 快照列可空且**无外键**；`status`/`error_class`/tokens/成本/耗时/`attempt_count` CHECK；6 个索引）与 `usage_attempts`（上游尝试明细，`UNIQUE(request_id, attempt_index)`，不建到 `usage_requests` 的 FK；2 个索引），全部表/列带中文注释；`0001~0012` 未改动。本 REQ 为**纯只读查询面**：网关写入方不在本 REQ，无写端点、不写审计；全部读查询固定走 `DbPools::reader()`（`DB_REPLICA_URL` 未配置回退 primary 并告警）。后端模块 `modules/usage`，路由挂 `/api/admin/v1/usage`（`AdminAuth`）与 `/api/portal/v1/usage`（`PortalAuth`），共 8 个 GET 端点。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/admin/v1/usage/requests` | 分页列表 `{items,total,page,page_size}`；`?keyword&tenant_id&model&status&key_prefix&from&to&page&page_size`，items 含 `tenant_name`，按 `created_at DESC, request_id DESC` |
| GET | `/api/admin/v1/usage/requests/{request_id}` | 请求全字段 + `price_snapshot`/`raw_usage` + `attempts[]`（attempt_index 升序）；不存在 `404` |
| GET | `/api/admin/v1/usage/overview` | KPI totals + `days[]`（仅有数据日期升序）；`?from&to`，缺省按 Asia/Shanghai 今天；管理端仪表盘/筛选统一按 Asia/Shanghai（UTC+8）日界 |
| GET | `/api/admin/v1/usage/report` | 维度聚合；`?from&to&tenant_id&group_by=key|tenant|model|channel&page&page_size`，默认 key、近 30 天 |
| GET | `/api/admin/v1/usage/report/export` | 同 report 过滤条件导出 UTF-8 BOM CSV（含成本/上游成本/毛利列，金额换算为元 6 位小数） |
| GET | `/api/admin/v1/usage/models` | 全部历史去重非空模型名 `{items:[...]}`（升序），供日志/账单模型筛选 |
| GET | `/api/portal/v1/usage/requests` | 同 admin 列表（无 `tenant_id`），固定本租户；member 仅见自己创建或被分配 key 的用量 |
| GET | `/api/portal/v1/usage/requests/{request_id}` | 详情 + attempts；跨租户或成员不可见 `404` |
| GET | `/api/portal/v1/usage/overview` | KPI + days（本租户 + 可见性），默认近 7 天；使用独立脱敏 DTO，不返回上游成本/利润/内部折扣/汇率加价/渠道与上游标识/价格快照/尝试记录 |
| GET | `/api/portal/v1/usage/report` | 聚合；`group_by=key|model`（默认 key），默认近 30 天 |
| GET | `/api/portal/v1/usage/report/export` | 门户脱敏 CSV 导出（维度/请求数/tokens/消费金额，金额换算为元） |
| GET | `/api/portal/v1/usage/models` | 本租户/成员可见的全部历史去重模型名 `{items:[...]}`（升序），供日志/账单模型筛选 |

- 校验与口径：`from`/`to` 为 RFC3339，`from>to` 或跨度 >366 天 `400`；`page` ≥1、`page_size` 1..=100（越界 `400`）；`keyword` 按 `like_pattern` 转义后 ILIKE 匹配 `request_id`/`key_prefix`/`key_name`。基于 `usage_requests` 聚合：`success_rate = success_count/requests`（空 `0.0`）、`profit_micro = cost_micro - upstream_cost_micro`（饱和减法）、`avg_ttft_ms` 仅统计成功且有首包的请求（空 0）、`avg_duration_ms` 空 0；`report` 排序 `cost_micro DESC, requests DESC, 维度值 ASC`，`key` 维度按 `(key_id, key_prefix)` 分组且 `key_name = max(key_name)`，非当前维度字段省略。单位：token 整数、成本为微货币单位（1e-6）、延迟/耗时为毫秒。
- portal 可见性：owner 见租户全部；member 仅见当前 `virtual_keys` 中 `created_by=me OR assigned_user_id=me` 的 key（硬删 key 的历史用量对 member 不可见，owner 仍可见）。
- 前端/仪表盘卡片见 `frontend/README.md`（含 admin 与 portal 路由、接口契约与测试）。

## 配置版本、审计与系统设置（REQ-012）

迁移 `0014_config_revisions_settings.sql` 新增 `config_revisions`（`id bigserial` = 单调版本号，`table_name` CHECK 于 7 张配置表白名单，`op IN ('insert','update','delete')`，`detail` 仅存 `new_id`/`old_id`）与 `system_settings`（`key` 主键、`value jsonb`、`updated_by`），并为 `audit_logs` 补建时间/动作/对象索引；`0001~0013` 未改动。函数 `mf_bump_config_revision()` 以 AFTER 触发器挂在 `providers`/`channels`/`channel_keys`/`model_aliases`/`route_targets`/`model_prices`/`groups` 上，任何写路径（含未来直接写库）都会在同一事务内追加版本行，`channel_keys` 变更不复制密钥/密文/哈希；事务回滚则版本行一起回滚。模块 `modules/audit`、`modules/config_revisions` 查询固定走 `DbPools::reader()`，`modules/settings` 读写与 portal 行为开关固定走 primary（`DbPools::writer()`）。

| 方法 | 路径 | 鉴权 | 说明 |
|------|------|------|------|
| GET | `/api/admin/v1/audit-logs` | `AdminAuth` | 审计分页列表 `{items,total,page,page_size}`；`?action&target_type&target_id&actor_type&actor_id&from&to&page&page_size`；items 含 `actor_name`、`detail`、`request_id`、`ip_address`，按 `created_at DESC, id DESC`；读不写审计 |
| GET | `/api/admin/v1/settings` | `AdminAuth` | 15 项设置 `{items:[{key,value,type,description,default_value,updated_by,updated_at}]}`；未落库返回默认值且 `updated_at:null` |
| PATCH | `/api/admin/v1/settings` | 仅 `super_admin` | 局部更新 `{"values":{"<key>":<json>}}`；未知键/类型错/空串/超长 `400`，普通 admin `403 forbidden`；同一事务 upsert 并写审计 `settings.update`（`detail={changed,before,after}`），返回更新后全部设置 |
| GET | `/api/admin/v1/config/revisions` | `AdminAuth` | 版本分页列表 `{items,total,page,page_size}`；`?table_name&from&to&page&page_size`（白名单外 `400`），按 `created_at DESC, id DESC` |
| GET | `/api/admin/v1/config/revisions/latest` | `AdminAuth` | `{revision,table_name,op,summary,created_at}`；空库返回 `{revision:0,...null}` |

- 设置白名单：`platform_name`（string，trim 后 1~64，默认 `模渡`）、`portal_registration_enabled`（bool，默认 `true`）、`portal_invite_enabled`（bool，默认 `true`）、`recharge_account_name`（string ≤64）、`recharge_bank_name`（string ≤128）、`recharge_account_number`（string ≤64）、`recharge_instructions`（string ≤500），以及汇率/平台限流配置项；充值收款字段默认空串，通过 `public-config` 暴露给门户。
- 行为开关：`portal_registration_enabled=false` 时 `POST /api/portal/v1/auth/register/tenant` 与 `/register/member` 返回 `403 registration_disabled`，且 `GET /api/portal/v1/auth/registration-info`/`public-config` 返回 `registration_enabled:false`（门户注册页/邀请页直接提示关闭，不显示表单）；`portal_invite_enabled=false` 时 `POST /api/portal/v1/tenant/member-invites` 返回 `403 invites_disabled`。开关读取用 primary，修改后立即生效。
- 参数校验：审计/版本列表的 `from`/`to` 为 RFC3339、`from>to` 或非法值 `400`；`page ≥1`、`page_size 1..=100` 越界 `400`。前端各列表默认每页 10 条（用户仍可通过分页器切换 10/20/50/100）。

## 优雅停机

正常服务阶段不设超时。只有收到 Ctrl+C 或 SIGTERM 后才停止接受新连接并开始 drain 计时，等待在途请求结束；超过 `SHUTDOWN_TIMEOUT_SECS`（默认 25s）则强制结束，退出码 0。未收到信号时服务持续运行。

## CI

`.github/workflows/ci.yml` 在 Linux 上先检查 `backend/migrations/*.sql` 的行尾（含 CRLF 即失败），再执行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`。
