# backend（mf-admin）后端约定

`backend` 是 ModelFerry 控制面服务 `mf-admin` 的 Rust crate，承载 admin 控制面、portal 与 gateway 三个接口面的 HTTP 适配，以及后续业务模块的垂直切片。

## 目录结构

```text
backend/src/
├── main.rs                      # 极薄入口：调用 bootstrap::run，失败时输出一次 fatal 错误链并 exit 1
├── lib.rs                       # 模块声明与对外导出（build_app / AppState / DbPools）
├── state.rs                     # AppState { db: DbPools, config: Arc<Config> }
├── bootstrap/                   # 进程生命周期
│   ├── mod.rs                   # run() / run_serve() / run_migrate()，顶层 fatal 错误输出
│   ├── cli.rs                   # serve / migrate 子命令解析
│   └── server.rs                # listener、axum::serve、信号监听与优雅停机
├── api/                         # HTTP 适配层（仅处理协议/序列化/错误映射）
│   ├── mod.rs
│   ├── error.rs                 # ApiError → 统一错误包 { "error": { code, message, request_id } }
│   ├── middleware/
│   │   ├── mod.rs
│   │   ├── client_ip.rs         # TCP peer / TRUSTED_PROXIES / XFF 解析与 ClientIp 扩展
│   │   └── request_id.rs        # x-request-id 解析/生成、响应头与日志
│   └── routes/
│       ├── mod.rs               # /livez、/readyz + 挂载三个接口面 + 404/405 兜底
│       ├── health.rs            # livez / readyz
│       ├── fallback.rs          # 404 / 405 统一错误包
│       ├── admin/mod.rs         # 接口面① admin-frontend → /api/admin/v1
│       ├── portal/mod.rs        # 接口面② portal-frontend → /api/portal/v1
│       └── gateway/mod.rs       # 接口面③ gateway 数据面 → /internal/gateway/v1
└── modules/                     # 业务功能模块（垂直切片，可被三个接口面复用）
    └── mod.rs                   # 模块注册与约定；后续在此挂载 auth/tenants/channels/wallets/...
```

## 三个接口面

| 接口面 | 调用方 | 挂载前缀 | 目录 | 独立性 |
|--------|--------|----------|------|--------|
| admin | admin-frontend（`apps/admin`） | `/api/admin/v1` | `api/routes/admin/` | 独立路由与鉴权（admin JWT），不得与其他面混用 |
| portal | portal-frontend（`apps/portal`） | `/api/portal/v1` | `api/routes/portal/` | 独立路由与鉴权（租户会话或虚拟 key），不得与其他面混用 |
| gateway | gateway 数据面（Phase 3） | `/internal/gateway/v1` | `api/routes/gateway/` | 独立路由与服务间凭据，不暴露给前端 |

- 每个接口面在各自 `mod.rs` 提供 `router() -> Router<AppState>`，由 `api/routes/mod.rs` 统一 `nest` 到上表前缀。
- 本 REQ 三个 router 均为空（合法请求返回 404 统一错误包，不泄露内部信息）；后续 REQ 在对应面新增真实端点。
- 禁止跨面挂载路由或共用鉴权中间件；HTTP DTO 与路由适配留在各自 `api/routes/<surface>/`。
- `/livez`、`/readyz` 是进程级健康检查，固定在根路径，不属于任何接口面。

## 模块约定

后续业务（租户/渠道/计费/审计等）一律在 `modules/<feature>/` 下按垂直切片组织：

```text
backend/src/modules/<feature>/
├── mod.rs          # 模块注册（export service/repository/error）
├── service.rs      # 业务规则
├── repository.rs   # 数据访问，显式区分写/读
├── dto.rs          # 模块内部传输结构（面向接口面的 HTTP DTO 放在 api/routes/<surface>/）
└── error.rs        # 模块错误类型，向上映射为 ApiError
```

- `api/` 只做 HTTP 层（协议、序列化、错误映射），不写业务规则。
- 业务规则在 `modules/<feature>/service.rs`；数据访问在 `repository.rs`。
- 写操作（含事务）使用 `DbPools::writer()`，读操作使用 `DbPools::reader()`；禁止绕过 `DbPools` 直接建池或混用读写连接。
- 同一模块可被多个接口面复用，但鉴权、DTO 与路由适配必须留在各自接口面。

## 错误包、请求 ID 与健康检查

 - 所有错误返回 `{"error":{"code","message","request_id"}}`，404/405 也走统一错误包。
 - 请求携带合法的 `x-request-id` 时原样回显，否则生成 UUID；响应头、错误体与日志使用同一 ID。
 - `client_ip` 与 `request_id` 一起写入请求 span：默认只记录 TCP peer（`ConnectInfo<SocketAddr>`），仅当 peer 命中 `TRUSTED_PROXIES` 时才解析 `X-Forwarded-For`（从右向左取首个非受信地址）或 `X-Real-IP`。审计写入统一带 `audit_logs.ip_address`，系统事件（`admin_seeded`）为空。
 - 携带密码的请求统一使用一次性挑战 + WebCrypto 信封：`GET /api/admin/v1/auth/credential-challenge?purpose=...` 返回 RSA 公钥 JWK；服务端以 `credential_challenges` 表的 SHA-256 哈希原子消费挑战，RSA-OAEP-SHA256 解出 AES-256-GCM key，AAD 为 `challenge_id`。明文密码字段一律 `400 invalid_request`。
- `GET /livez` 不访问数据库；`GET /readyz` 带 2s 超时检查 primary 与已配置 replica，失败返回 503。

## 优雅停机

- 正常服务阶段不设超时。只有收到 Ctrl+C / SIGTERM 后才停止接受新连接并开始 drain 计时。
- drain 时长由 `SHUTDOWN_TIMEOUT_SECS` 控制（默认 25s）；超时则强制结束，进程退出码 0。
- Linux SIGTERM 分支以 `cfg(unix)` 提供，Windows 本机仅实测 Ctrl+C。

## Schema 注释约定

与 `BA/decisions/ADR-001-modelferry-architecture.md` §11.4 一致，所有数据库变更必须遵守：

- **新建表、新增列必须带注释**：在同一个迁移文件中使用 PostgreSQL `COMMENT ON TABLE <table> IS '...'` 与 `COMMENT ON COLUMN <table>.<column> IS '...'` 添加简明中文注释；表注释说明业务用途，列注释说明字段语义、取值、单位与默认值含义。
- **迁移发布后不可修改**：已应用过的迁移文件不得修改（会破坏 sqlx checksum），补充注释只能新增迁移文件。
- **缺注释视为缺陷**：Code Review / QA 门禁中，新增 DDL 缺少对应 COMMENT 按缺陷（P2）处理。
- 迁移由 `sqlx::migrate!` 在编译期嵌入；`crates/mf-store/build.rs` 跟踪迁移目录，迁移文件变化会自动触发 `mf-store`/`mf-admin` 重编译，缓存异常时执行 `cargo clean -p mf-store` 后重建。运行中的旧二进制不会热更新迁移，需升级并重启。
- `mf_store::run_migrations` 在迁移后校验 `_sqlx_migrations`：内嵌版本必须全部已应用且 `success=true`，数据库存在二进制未知版本视为二进制过旧；`migrate` 子命令与启动 auto-migrate 路径不一致即失败，成功时日志列出版本。
- 迁移文件必须保持 LF 行尾（`.gitattributes` 统一、CI 检查 CRLF）；本地开发库的 checksum 基线重建流程见根 `README.md`。

## 租户 / 用户 / 钱包与账本

- 模块：`modules/tenants`、`modules/users`、`modules/wallets`（含 `ledger.rs`），路由在 `api/routes/admin/{tenants,users,wallets}.rs` 并挂载到 `/api/admin/v1`；三个模块均使用 `AdminAuth`（任意 active 管理员），不套 `RequireSuperAdmin`。
- 写操作在同一事务内写 `audit_logs`（`tenant_created/updated/deleted`、`user_created/updated/deleted`），带 `request_id` 与来源 IP，`detail` 不含敏感信息。
- 钱包余额的唯一写入路径是 `modules/wallets/ledger.rs::append_entry`：钱包行 `FOR UPDATE` → `INSERT quota_ledger ... ON CONFLICT (idempotency_key) DO NOTHING`（冲突不重复入账）→ 成功才 `UPDATE wallets` 余额/`version + 1`/`updated_at` 并回填 `balance_after`；`amount` 不可为 0，不变量为 `wallets.balance = SUM(quota_ledger.amount)`。禁止任何 handler/service 直接改余额，REQ-008 充值/调账复用该函数。
- 迁移 `0006_tenant_user_wallet.sql` 建立 `tenants/users/wallets/quota_ledger` 四表（含中文表/列注释）；`0001~0005` 保持不变。

## 本地门禁

在仓库根目录执行：

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

环境变量、迁移与本地启动说明见仓库根 `README.md`。
