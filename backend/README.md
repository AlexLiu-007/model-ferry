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
│   ├── cli.rs                   # serve / migrate / notify-expiry 子命令解析
│   └── server.rs                # listener、axum::serve、信号监听与优雅停机
├── api/                         # HTTP 适配层（仅处理协议/序列化/错误映射）
│   ├── mod.rs
│   ├── error.rs                 # ApiError → 统一错误包 { "error": { code, message, request_id } }
│   ├── middleware/
│   │   ├── mod.rs
│   │   ├── bearer.rs            # Authorization: Bearer 令牌提取（admin/portal 共用）
│   │   ├── client_ip.rs         # TCP peer / TRUSTED_PROXIES / XFF 解析与 ClientIp 扩展
│   │   ├── rate_limit.rs        # portal 公开端点 per-IP 60s 内存滑窗限流（可注入时钟）
│   │   └── request_id.rs        # x-request-id 解析/生成、响应头与日志
│   └── routes/
│       ├── mod.rs               # /livez、/readyz + 挂载三个接口面 + 404/405 兜底
│       ├── health.rs            # livez / readyz
│       ├── fallback.rs          # 404 / 405 统一错误包
│       ├── admin/mod.rs         # 接口面① admin-frontend → /api/admin/v1
│       ├── portal/{mod,auth,tenant}.rs  # 接口面② portal-frontend → /api/portal/v1（注册/登录/成员邀请）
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
- admin 与 portal 已有真实端点；gateway 已提供内部快照与节点心跳端点（REQ-037，见下方「内部网关快照与节点心跳」），其余内部路径返回 404 统一错误包。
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
 - 统一安全响应头中间件 `api/middleware/security_headers.rs`：所有响应注入 `x-content-type-options: nosniff`、`x-frame-options: DENY`、`referrer-policy: no-referrer`、`permissions-policy: camera=(), microphone=(), geolocation=()`、`content-security-policy: default-src 'none'; frame-ancestors 'none'`，默认 `cache-control: no-store`（处理器已设置 `Cache-Control` 时不覆盖）。
 - 管理端认证限流：`/api/admin/v1/auth/login` 10 次/分钟、`/credential-challenge` 30 次/分钟（复用 `api/middleware/rate_limit.rs` 的 `ClientIp` 60 秒内存滑窗），超限返回 `429 too_many_requests`。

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
- `mf_store::run_migrations` 在迁移后校验 `_sqlx_migrations`：内嵌版本必须全部已应用且 `success=true`，数据库存在二进制未知版本视为二进制过旧；`migrate` 子命令与启动 auto-migrate 路径不一致即失败，成功时日志列出版本；`sqlx` 迁移执行失败时错误信息附带内嵌版本、已应用版本与失败版本列表。
- 迁移文件必须保持 LF 行尾（`.gitattributes` 统一、CI 检查 CRLF）；本地开发库的 checksum 基线重建流程见根 `README.md`。

## 门户注册、成员邀请与限流

- 模块：`modules/portal_auth`（租户/成员注册、登录、`me`/`logout`、会话校验）、`modules/tenant_invites`（成员邀请创建/列表/撤销、邀请原子消费、owner 成员列表与成员软移除）；路由在 `api/routes/portal/{auth,tenant}.rs`，共 12 个端点，挂载到 `/api/portal/v1`。
- 迁移 `0007_portal_registration.sql`：`users` 增加 `password_hash`/`role`/`registered_via`/`registered_at`/`last_login_at` 与部分唯一索引 `users_tenant_owner_key`（每租户至多一个 owner）；新表 `tenant_member_invites`、`portal_sessions`；`credential_challenges.purpose` 扩展为 7 值（新增 `tenant_register`/`member_register`/`portal_login`）。`users.tenant_id` 保持 `NOT NULL`，`0001~0006` 不变。
- 开放租户注册在单事务内完成：字段校验 → 建租户（slug 缺省 `t-` + 8 位小写字母数字，冲突最多重试 3 次）→ 零余额钱包（CNY）→ `role=owner` 用户（Argon2id `password_hash`、`registered_via='portal_signup'`）→ 审计；不自动登录。建租户 + 钱包复用 `modules/tenants/service.rs::insert_tenant_with_wallet`，管理端 `POST /api/admin/v1/tenants` 与 `POST /api/admin/v1/users` 路由已移除。
- 成员邀请 token 为 32 字节随机 base64url，仅创建时返回原文，库中只存 SHA-256；接受时使用 `UPDATE ... WHERE status='pending' AND expires_at > now() AND lower(email)=lower($1)` 原子消费并创建 `role=member`/`registered_via='member_invite'` 用户。`registration-info` 与成员注册对未知/已用/撤销/过期/邮箱不匹配统一 `400 invalid_request`。
- 鉴权隔离：`PortalAuth` 只接受 `role=owner|member`；`AdminAuth` 只接受 `role=admin|super_admin|operations|finance` 且要求 `admin_sessions`。两类令牌互调对方接口均返回 `401 unauthorized`。非 owner 调用成员/邀请接口返回 `403 forbidden`。
- 管理端角色权限（REQ-061）：`modules/auth/permissions.rs` 定义角色-权限点矩阵，`/api/admin/v1/auth/login` 与 `/me` 返回 `permissions[]`，路由以 `Require*` 权限守卫校验。`super_admin` 拥有全部权限；`admin` 保留历史权限（除管理员账号/平台设置/汇率与时段写/用量映射写）；`operations` 仅可访问租户（不含删除与余额）、渠道（不含成本折扣）、模型/版本/路由目标、用量日志/概览（财务字段服务端脱敏为 0/null）且不可访问钱包/充值/报表/定价与限流/计费项/审计/系统设置；`finance` 可访问钱包/调账、充值审核、账单报表、租户折扣、汇率设置、时段规则、模型价格/默认折扣、渠道成本折扣、用量日志/报表、计费项与审计日志（租户只读、渠道只读基础信息且脱敏 auth_config、模型只读目录），不可访问渠道/模型写、路由目标、租户写、管理员账号与系统设置。
- 门户会话鉴权分两步：令牌缺失/无效、jti 无会话、会话已撤销或过期 → `401 unauthorized`；会话有效但用户 `status=disabled` 或已软移除（`removed_at` 非空）→ `403 account_disabled`；会话有效但租户 `status=disabled` → `403 forbidden`。`POST /api/portal/v1/auth/logout` 使用 session-only 校验（`PortalSessionAuth`），用户/租户被禁用时仍可撤销自身会话。
- 限流：`api/middleware/rate_limit.rs` 按 `ClientIp` 做 60 秒内存滑窗，挂在 portal 公开路由与管理端认证路由上；portal 的 `credential-challenge`/`registration-info`/`register/tenant`/`register/member` 合计 30 次/分钟、`login` 10 次/分钟；管理端 `credential-challenge` 30 次/分钟、`login` 10 次/分钟；超限返回 `429 too_many_requests`。计数为单进程内存，多副本各自计数，生产由网关/Ingress 兜底（不引入 Redis）。
- 成员邀请链接由可选配置 `PORTAL_PUBLIC_URL` 拼接为 `{base}/register?token=...`（自动去除结尾 `/`）；未配置时返回相对路径 `/register?token=...`。
- portal 审计动作：`tenant_registered`、`portal_user_registered`、`member_invite_created`、`member_invite_revoked`、`member_invite_accepted`、`member_removed`、`portal_login_success`、`portal_login_failed`、`portal_logout`，全部带 `request_id` 与 `ip_address`，`detail` 不含 token 原文、密码或密文。
- 成员软移除（REQ-032）：迁移 `0025_tenant_member_removal.sql` 为 `users` 增加可空 `removed_at timestamptz`、`removed_by uuid REFERENCES users(id)`，将 `users_disabled_reason_check` CHECK 扩展为 `manual`/`tenant_disabled`/`removed`，新增部分索引 `users_tenant_active_idx (tenant_id) WHERE removed_at IS NULL` 与中文注释；`0001~0024` 未改动。`DELETE /api/portal/v1/tenant/members/{id}`（`PortalAuth`，仅 owner）单事务内 `FOR UPDATE` 锁定本租户成员：不存在、已移除或跨租户 → `404 not_found`；目标 `role != member`（含 owner 自身）→ `400 invalid_request`；非 owner 调用 → `403 forbidden`。成功时写 `removed_at=now()`/`removed_by=actor`/`status='disabled'`/`disabled_reason='removed'`，吊销该用户全部未吊销 `portal_sessions`，写审计 `member_removed`（`actor_type='user'`、`target_type='user'`，detail `{tenant_id, member_id, email, display_name}`），返回 `204 No Content`。不删除用户行，历史用量/Key/充值/邀请记录保留；`GET /api/portal/v1/tenant/members` 及总数排除 `removed_at IS NOT NULL`；被移除用户登录返回 `403 account_disabled`（审计原因 `removed`），既有会话已吊销返回 `401 unauthorized`。

## 租户 / 用户 / 钱包与账本

- 模块：`modules/tenants`、`modules/users`、`modules/wallets`（含 `ledger.rs`），路由在 `api/routes/admin/{tenants,users,wallets}.rs` 并挂载到 `/api/admin/v1`；按 REQ-061 权限矩阵区分读写：租户读取 `RequireTenantRead`、更新 `RequireTenantManage`（super_admin/admin/operations）、删除 `RequireTenantDelete`（super_admin/admin）；租户 Key 读取/修改 `RequireTenantKeyRead/Manage`；用户状态更新 `RequireUserManage`、删除 `RequireUserDelete`；钱包/账本读取 `RequireWalletRead`、调账 `RequireWalletAdjust`（super_admin/admin/finance）。
- 写操作在同一事务内写 `audit_logs`（`tenant_created/updated/deleted/disabled/enabled`、`users_restored`、`user_created/updated/deleted`），带 `request_id` 与来源 IP，`detail` 不含敏感信息。
- 租户禁用级联：`PATCH /tenants/{id}` 的 `status` 实际变为 `disabled` 时，同事务将该租户全部 `active` 用户置 `disabled` 并写 `disabled_reason='tenant_disabled'`（手动禁用者不覆盖）；`disabled→active` 且提供非空 `restore_user_ids` 时先校验 id 全部属于该租户（否则 `400 invalid_request` 回滚），仅恢复所选且当前 `disabled` 的用户并清空原因；同一状态变更不级联/不恢复。`GET /tenants/{id}/disabled-users` 返回该租户被禁用用户（`tenant_disabled` 在前、`manual` 在后，再按邮箱）。
- 用户手动启停维护原因：`PATCH /users/{id}` 禁用写 `disabled_reason='manual'`、启用清空；`UserSummary` 与门户 `TenantMemberSummary` 均返回 `disabled_reason`。
- 租户树列表 `GET /api/admin/v1/tenants/tree`（`AdminAuth`）：返回 `{items,total,page,page_size}`，每个租户项在 `TenantSummary` 字段上追加 `users`（该租户全部 `UserSummary`，owner 排最前、其后按创建时间升序），`total/page_size` 按租户计；`keyword` 同时匹配租户名称/Slug 与用户邮箱/显示名称（`GET /tenants` 同步支持用户关键字匹配），`status` 过滤租户状态；单事务内一次查询当前页租户与 `list_users_for_tenants` 聚合，避免 N+1。
- 单位（REQ-035）：钱包余额/冻结/信用额度、账本金额/余额、充值金额统一为 **micro-CNY（1 元 = 1,000,000 micro）**；迁移 `0027_billing_units_micro_cny.sql` 将既有「分」数据 ×10000 并更新列注释。
- 钱包余额的唯一写入路径是 `modules/wallets/ledger.rs::append_entry`：钱包行 `FOR UPDATE` → `INSERT quota_ledger ... ON CONFLICT (idempotency_key) DO NOTHING`（冲突不重复入账）→ 成功才 `UPDATE wallets` 余额/`version + 1`/`updated_at` 并回填 `balance_after`；`amount` 不可为 0，不变量为 `wallets.balance = SUM(quota_ledger.amount)`。禁止任何 handler/service 直接改余额，REQ-008 充值/调账复用该函数。
- 冻结账本（REQ-035）：`quota_ledger` 增加 `frozen_delta`/`frozen_after`（默认 0），CHECK 放宽为 `amount <> 0 OR frozen_delta <> 0`（允许 reserve/refund 仅变更冻结额）；现有充值/调账入账写 `frozen_delta=0`、`frozen_after=钱包当前 frozen`，账本列表/调账响应返回 `frozen_delta/frozen_after`；不变量 `wallets.frozen = SUM(quota_ledger.frozen_delta)`。
- 租户分组（REQ-035）：迁移 `0029` 为 `tenants` 增加可空 `group_id uuid REFERENCES groups(id)` 与索引；租户列表/详情/更新 DTO 返回 `group_id/group_name`；`PATCH /tenants/{id}` 的 `group_id` 支持 `uuid` 绑定或 `null` 清空（省略不变），绑定时校验分组存在且 `status='active'`，否则 `400`。
- 迁移 `0006_tenant_user_wallet.sql` 建立 `tenants/users/wallets/quota_ledger` 四表（含中文表/列注释）；`0007_portal_registration.sql` 追加门户注册字段/表；`0008_user_disabled_reason.sql` 为 `users` 增加可空 `disabled_reason`（`manual`/`tenant_disabled` CHECK）与中文注释；`0009_recharge_orders.sql` 新增充值申请与凭证附件两表；`0010_virtual_keys.sql` 新增租户 API Key 表 `virtual_keys`；`0001~0009` 保持不变。

## 门户钱包余额（REQ-023）

- 接口：`GET /api/portal/v1/wallet`（`PortalAuth`，owner 与 member 均可调用），只读当前登录用户所属租户的钱包；复用 `modules/wallets/service.rs::find_by_tenant`（主库读，保证充值审核/调账入账后读到最新余额）。
- 响应：`{ "balance": 100500000, "currency": "CNY", "updated_at": "2026-12-25T06:00:00Z" }`；`balance` 为整数 micro-CNY（1 元 = 1,000,000 micro；REQ-035 起），`updated_at` 为 RFC3339；最小字段集，不返回 `tenant_id`/`tenant_name`/`version` 等其他数据。
- 错误：未认证/无效令牌 `401 unauthorized`；禁用用户 `403 account_disabled`、禁用租户 `403 forbidden`；租户或钱包不存在 `404 not_found`；内部错误 `500`，统一错误包并带 `request_id`。
- 路由：`api/routes/portal/wallet.rs`，挂载到 `/api/portal/v1/wallet`；无新迁移，不改钱包/账本写入路径与权限。

## 充值审核与调账

- 模块：`modules/recharge/{dto,repository,service,validation}.rs`；路由在 `api/routes/portal/recharge.rs`（挂 `/api/portal/v1/recharge-orders`）与 `api/routes/admin/recharge.rs`（挂 `/api/admin/v1/recharge-orders`）；调账复用管理端钱包路由 `POST /api/admin/v1/tenants/{id}/wallet/adjust`（`routes/admin/wallets.rs`）。
- 迁移 `0009_recharge_orders.sql`：`recharge_orders`（`amount > 0`、`status IN ('pending','approved','rejected')`、`tenant_id`/`submitted_by`/`reviewed_by` 外键，`(tenant_id, created_at DESC)`、`(status, created_at DESC)`、`(created_at DESC)` 索引）与 `recharge_attachments`（`order_id` 级联外键、`file_name/content_type/size_bytes/content bytea`、`(order_id)` 索引），全部表/列带中文注释。
- 校验常量集中在 `modules/recharge/validation.rs`（单位 micro-CNY，REQ-035）：充值金额 `MIN_ORDER_AMOUNT=10_000`（0.01 元）~ `MAX_ORDER_AMOUNT=1_000_000_000_000_000`（10 亿元）；调账金额非 0 且 `|amount| <= MAX_ORDER_AMOUNT`（`i64::MIN` 拒绝）；`MAX_ATTACHMENTS=3`、`MAX_ATTACHMENT_BYTES=2 MiB`、MIME 白名单（`image/png`、`image/jpeg`、`image/webp`、`application/pdf` 及 `png/jpeg/webp/pdf` 简写归一化）、`transfer_ref` 1~128、`remark` ≤500、`reason`/`review_remark` 1~500、调账幂等键 8~128；base64 严格解码使用 workspace 既有 `base64 0.22`，未新增依赖。
- 请求体上限：portal 充值路由局部配置 `DefaultBodyLimit::max(12 MiB)`（`MAX_RECHARGE_BODY_BYTES`），覆盖 3 个附件 × 2 MiB 解码后经 base64 膨胀（≈8 MiB）加 JSON 开销；单文件解码后仍以 2 MiB 校验（超过返回 `400 invalid_request`），其它路由保持 axum 默认 2 MiB 限制。
- 门户可见性：owner 可见本租户全部申请，member 仅本人提交的；详情/附件越权或跨租户统一 `404 not_found`。列表与审计只含附件元数据，附件内容仅由下载端点按需读取。
- 审核通过单事务：订单 `FOR UPDATE` → 非 `pending` 返回 `409` → 更新 `approved`/`reviewed_by`/`reviewed_at`/`review_remark` → `append_entry(kind=recharge_approve, amount=+order.amount, idempotency_key="recharge:{order_id}", ref_id=order_id)` → 审计 `recharge_approved` → 返回 `{order,wallet}`；重复审核由状态守卫拒绝，账本幂等键兜底不重复入账。驳回仅更新订单状态并审计 `recharge_rejected`，不写账本、不动钱包。
- 手动调账单事务：租户存在（`404`）→ 钱包 `FOR UPDATE`（`404`）→ 校验 `amount != 0 && |amount| <= 1e15`、`reason` 1~500、幂等键 8~128（缺省生成 `adjust:{uuid}`）→ 负数先校验 `balance + amount >= 0`（否则 `409`）→ `append_entry(kind=adjust, ref_id=idempotency_key)` → 审计 `wallet_adjusted`（Duplicate 时返回既有账本行且不重复审计）。钱包写入仍只经 `append_entry`；入账写 `frozen_delta=0/frozen_after=frozen`。
- 审计：`recharge_submitted`、`recharge_approved`、`recharge_rejected`（`target_type='recharge_order'`）与 `wallet_adjusted`（`target_type='wallet'`），带 `request_id` 与来源 `ip_address`，`detail` 含金额/余额/备注，不含附件内容或敏感信息。

## 租户 API Key（虚拟密钥）

- 模块：`modules/virtual_keys/{mod,dto,repository,service,validation}.rs`；路由 `api/routes/portal/keys.rs`（挂 `/api/portal/v1/keys`）与 `api/routes/admin/keys.rs`（挂 `/api/admin/v1/tenants/{id}/keys`）。
- 迁移 `0010_virtual_keys.sql`：`virtual_keys`（`tenant_id`/`created_by`/`assigned_user_id` 外键，`key_hash bytea UNIQUE`，`status IN ('active','disabled')` CHECK，`(tenant_id, created_at DESC)`、`(created_by)`、`(assigned_user_id)` 三个索引，全部表/列中文注释）；`0001~0009` 未改动；不建 usage 表（D3）。
- 迁移 `0022_virtual_key_allowed_models.sql`：为 `virtual_keys` 增加 `allowed_models text[] NOT NULL DEFAULT '{}'` 与 `virtual_keys_allowed_models_no_empty` CHECK（禁止空串元素），带中文列注释；既有 Key 行默认 `{}`；`0001~0021` 未改动。
- 迁移 `0023_virtual_key_rate_limits.sql`：为 `virtual_keys` 增加可空 `rpm_limit bigint`（`virtual_keys_rpm_limit_positive` CHECK：`NULL` 或 `> 0`）与 `tpm_limit bigint`（`virtual_keys_tpm_limit_positive` CHECK：`NULL` 或 `> 0`），带中文列注释；既有 Key 行默认 `NULL`（不限额）；`0001~0022` 未改动。
- 迁移 `0050_tenant_rate_limits.sql` 为 `tenants` 临时增加 `rpm_limit`/`tpm_limit`；迁移 `0052_tenant_rate_limit_rules.sql` 新建 `tenant_rate_limits`（`tenant_id` 必填、`alias_id` 可空，`alias_id IS NULL` 为租户级规则，非空为租户+模型规则；同作用域唯一），回填既有租户列后删除 `tenants.rpm_limit/tpm_limit`，并把 `tenant_rate_limits` 纳入 `config_revisions` 白名单与触发器。租户编辑 `PATCH /api/admin/v1/tenants/{id}` 不再接受 RPM/TPM 字段。
- 管理端租户限流 API：`GET /api/admin/v1/tenant-rate-limits`（分页、关键字搜租户/模型）、`POST /api/admin/v1/tenant-rate-limits`、`PATCH /api/admin/v1/tenant-rate-limits/{id}`、`DELETE /api/admin/v1/tenant-rate-limits/{id}`；规则至少配置 RPM/TPM 之一，范围 RPM `1..=1_000_000`、TPM `1..=1_000_000_000`，租户/模型不存在返回 400，同作用域重复返回 409；运营/管理员可写，财务仅可读。审计动作 `tenant_rate_limit_created/updated/deleted`。门户 `/auth/me` 只读返回租户级规则（alias_id IS NULL）的 `rpm_limit/tpm_limit`；网关快照新增 `tenant_rate_limits` 并去除 `tenants` 上的限额字段。
- 迁移 `0026_virtual_key_approval.sql`：为 `virtual_keys` 增加 `approval_status text NOT NULL DEFAULT 'approved'`（`virtual_keys_approval_status_check` CHECK：`pending`/`approved`/`rejected`）、可空 `reviewed_by uuid REFERENCES users(id)` 与 `reviewed_at timestamptz`，带中文列注释；既有 Key 行默认 `approved`；`0001~0025` 未改动。
- 审批语义（REQ-026）：owner 创建 Key 直接 `approval_status='approved'`，member 创建为 `pending`；「正常使用」口径为 `approval_status='approved' AND status='active'`（Phase 3 网关执行）；`status`（active/disabled）启停语义不变。创建/列表/详情/更新/审批响应均含 `approval_status`、`reviewed_by`、`reviewed_at`（创建时审批人/时间为 `null`）。`POST /api/portal/v1/keys/{id}/approve` 与 `POST /api/portal/v1/keys/{id}/reject`（`PortalAuth`，仅 owner）在单事务内 `FOR UPDATE` 锁定本租户 Key：非 owner `403`、跨租户/不存在 `404`、非 `pending`（含已通过、已拒绝、owner 自建）`409`；成功写入 `approval_status`/`reviewed_by`/`reviewed_at`/`updated_at`，审计 `virtual_key_approved`/`virtual_key_rejected`（`target_type='virtual_key'`，detail 含 `tenant_id`/`name`/`key_prefix`/`approval_status`），返回最新 Key 详情。`rejected` 为终态；member 仍可删除自己创建的 pending/rejected Key；创建审计 `virtual_key_created` detail 增加 `approval_status`；既有更新/删除/admin 启停保留审批字段不变。
- TPM/RPM 限额（REQ-025）：创建/列表/详情/更新响应均含 `rpm_limit: number|null`（每分钟请求数）与 `tpm_limit: number|null`（每分钟 Token 数），`null`=不限额；`POST /api/portal/v1/keys` 接受可选 `rpm_limit`/`tpm_limit`（缺省 `null`）；`PATCH /api/portal/v1/keys/{id}` 两字段均三态：缺省保持、`null` 清空、正整数设置。合法范围 RPM `1..=1_000_000`（`MAX_RPM_LIMIT`）、TPM `1..=1_000_000_000`（`MAX_TPM_LIMIT`），0/负/超限/非整数均 `400 invalid_request`。仅 owner 可设置/清空（`can_assign`）：member 创建传任一非空 `400`、更新传任一（含 `null`）`403`。创建审计 `virtual_key_created` detail 含 `rpm_limit`/`tpm_limit`；更新审计 `virtual_key_updated` detail 含两字段，`changed_fields` 在请求提供时含对应字段。admin 启停保持原限额不变。Phase 3 网关限流执行不在本 REQ 范围。
- 模型访问范围（REQ-024，REQ-031 语义修订）：创建/列表/详情/更新响应均含 `allowed_models: string[]`；`POST /api/portal/v1/keys` 与 `PATCH /api/portal/v1/keys/{id}` 接受可选 `allowed_models`（创建缺省/空数组=不可访问任何模型；更新缺省保持原值，提供则整体替换，空数组清空=不可访问任何模型；非空=仅可访问所列模型）。元素 trim 后非空且无控制字符，按 `lower(name)` 匹配 `status='active'` 的 `model_aliases` 并归一化为目录规范 `name`，重复按规范名去重保序；未知/停用模型、空串、非字符串数组、超过 100 项均 `400 invalid_request`。权限沿用 `can_manage`（owner 任意；member 仅自己创建）；创建审计 `virtual_key_created` detail 与更新审计 `virtual_key_updated` detail（提供时）记录 `allowed_models`，更新 `changed_fields` 含 `allowed_models`。Phase 3 网关按 Key 执行访问控制不在本 REQ 范围。迁移 `0024_virtual_key_allowed_models_comment.sql` 仅将 `allowed_models` 列注释更新为「空数组=不可访问任何模型；非空=仅可访问所列模型」，不改 schema/数据；`0001~0023` 未改动。
- 门户模型目录：`GET /api/portal/v1/models`（`PortalAuth`，owner 与 member 均可调用，未认证 `401`），返回 `{ "items": [{ "id", "name", "owned_by", "provider_id", "provider_name", "description", "input_modalities", "output_modalities", "supports_structured_output", "supports_tools", "max_context_tokens", "max_output_tokens", "thinking_enabled", "reasoning_efforts", "entry_protocols", "protocols" }] }`，仅含 `status='active'` 且 active 版本存在路由目标（已上架，REQ-045/REQ-042）的模型别名，按 `name` 升序；不返回停用或未上架模型或管理端字段。`provider_id`/`provider_name` 来自模型别名绑定供应商（join `providers`，REQ-049）；`entry_protocols: string[]` 为模型对外入口协议集合（REQ-041，默认 `["openai_chat","openai_responses","anthropic_messages"]`）；`protocols: string[]` 为 active 版本全部路由目标 `protocols` 的并集去重，按 `protocols::PROTOCOL_CODES` 白名单顺序排序。支持可选 query `provider_id=<uuid>` 过滤该供应商已上架模型（REQ-049）：不传返回全部，不存在的 `provider_id` 返回 `200` 空列表，非法 UUID 返回 `400 invalid_request`（统一 API 错误格式）。路由在 `api/routes/portal/models.rs`，查询复用 `modules/models`。
- 生成：`validation::generate_key_from_bytes([u8;32]) -> (secret, key_prefix, key_hash)`，`generate_key()` 用 `ring::rand::SystemRandom` 取随机字节；`sk-mf-` + base64url 无填充（49 字符），`key_prefix = secret[..12]`，`key_hash = SHA-256(secret)`（`ring::digest`）。明文仅出现在创建响应，库/列表/详情/审计/日志均不含明文或哈希。
- 校验常量在 `modules/virtual_keys/validation.rs`：`MAX_KEYS_PER_TENANT=100`、name 1~64 字符（trim 后非空、无控制字符）、status ∈ {active,disabled}；`visible_to`（owner 全部；member `created_by=me OR assigned_user_id=Some(me)`）、`can_manage`（owner 任意；member 仅自己创建）、`can_assign`（仅 owner）、`next_disabled_at`（disabled 写 now、恢复 active 清空）。
- 创建事务：`SELECT id FROM tenants WHERE id=$1 FOR UPDATE` → 计数 ≥100 → `409` → assigned 同租户校验（否则 400）→ 解析并归一化 `allowed_models`（缺省 `[]`）→ INSERT（`key_hash`/`key_prefix`/`allowed_models`）→ 审计 `virtual_key_created`（detail 含 `allowed_models`）→ 返回明文一次。
- 更新/删除：`SELECT ... FOR UPDATE`（本租户）→ 不可见 `404` → 可见但无权 `403` → 校验 → UPDATE/DELETE → 审计，同一事务。member 传 `assigned_user_id`（创建 400 / 更新 403）。列表/详情/更新响应含 `created_by_role`（创建者角色 `owner`/`member`）；成员创建的 Key（`created_by_role != 'owner'`）PATCH 传 `assigned_user_id`（含 `null`）返回 `403 key_assign_forbidden`（message「成员创建的 Key 不支持分配」），owner 创建的 Key 可分配/取消分配；owner 创建时可分配、member 创建时不可分配保持。
- admin：只读列表（租户不存在 404）+ `PATCH {status}` 启停（key 不属于该租户 404）；审计 `virtual_key_updated`，`actor_type='admin'`；不提供创建/删除/分配/改名。
- 审计动作：`virtual_key_created` / `virtual_key_updated` / `virtual_key_deleted` / `virtual_key_approved` / `virtual_key_rejected`，`target_type='virtual_key'`，带 `request_id` 与 `ip_address`，`detail` 不含 secret/key_hash。

## 供应商、渠道与渠道密钥池

- 模块：`modules/providers/{mod,dto,repository,service,validation}.rs`；`modules/channels/{mod,dto,repository,service,validation,crypto,keys}.rs`；路由 `api/routes/admin/{providers,channels}.rs`，挂载到 `/api/admin/v1/providers` 与 `/api/admin/v1/channels`，全部要求 `AdminAuth`（任意 active 管理员）。
- 迁移 `0011_providers_channels.sql`：新增 `providers`（`code` 唯一）、`channels`（`provider_id` 外键、`weight 0..1000`、`status IN ('active','disabled')`、`UNIQUE(provider_id, lower(name))`、`provider_id`/`status` 索引）与 `channel_keys`（`channel_id` 外键、`secret_ciphertext`/`secret_last4`、`weight 0..1000`、`expires_at`、`UNIQUE(channel_id, lower(label))`、`channel_id`/`status` 索引），全部表/列带中文注释；`0019_drop_channel_key_priority_group.sql` 移除 `channel_keys.priority_group`；`0001~0010` 未改动。
- 渠道密钥的 `priority_group` 已彻底移除：`0019_drop_channel_key_priority_group.sql` 删除 `channel_keys.priority_group` 列；请求体（`deny_unknown_fields`）、列表过滤参数、响应、审计 detail 与 `changed_fields` 均不再包含该字段，列表仅支持 `status` 过滤，`initial_secret` 也不写入优先级分组。
- 配置与加密：`CHANNEL_SECRET_KEY` 为标准 base64 的 32 字节，`APP_ENV=prod` 时必填且缺失/非法启动失败；dev/test 留空时由 `JWT_SECRET` 派生 `SHA-256("model-ferry:channel-secret:v1:" || JWT_SECRET)` 并在启动输出 WARNING。`modules/channels/crypto.rs` 使用 `ring::aead` 的 AES-256-GCM 与随机 12 字节 nonce，密文格式为 `v1:` + 标准 base64(nonce || ciphertext+tag)，`secret_last4` 取明文末 4 个字符。轮换 `CHANNEL_SECRET_KEY`（或派生场景的 `JWT_SECRET`）会使既有渠道密钥无法解密，需通过 `PATCH /api/admin/v1/channels/{id}/keys/{key_id}` 重新提交 `secret`；当前不支持自动重加密。
- 接口：`GET/POST /providers`、`GET/PATCH/DELETE /providers/{id}`（`code` 创建后不可改；被模型别名 `provider_id` 引用删除返回 `409`，不再检查渠道；请求/响应不含 `auth_config`，`POST/PATCH` 传 `auth_config` 返回 `400`）；`GET/POST /channels`、`GET/PATCH/DELETE /channels/{id}`（渠道独立于供应商：不接收 `provider_id`（传则 `400`），响应无 `provider_id/provider_code/provider_name`，列表不按供应商筛选；渠道名允许重名（非唯一 `lower(name)` 索引）；`base_url` 必须以 `http://`/`https://` 开头、无空白且 ≤255；`weight 0..1000`；有密钥删除 `409`；REQ-040 增 `protocol_base_urls`（JSON 对象：协议白名单键 -> http(s) URL ≤255，默认 `{}`，响应/列表/审计含该字段，非法 `400`））；`GET/POST /channels/{id}/keys`、`PATCH/DELETE /channels/{id}/keys/{key_id}`（`secret` 8..16384 字符，支持 Service Account JSON/PEM 私钥、`label` 同渠道 `lower(label)` 唯一、不属于该渠道返回 `404`、`PATCH secret` 轮换加密并更新 last4、`expires_at` 显式 `null` 清空）；`POST /channels/{id}/test` 返回 `200 {"channel_id", "status":"not_implemented", "message":"连通性测试占位：网关数据面接入后启用"}`，不发起外部网络请求。
- 响应与审计：渠道密钥响应仅含 `secret_last4`，任何列表/详情/审计/日志均不含明文或密文。审计动作 `provider_created`/`provider_updated`/`provider_deleted`、`channel_created`/`channel_updated`/`channel_deleted`、`channel_key_created`/`channel_key_updated`/`channel_key_deleted`，`target_type` 分别为 `provider`/`channel`/`channel_key`，全部携带 `request_id` 与 `ip_address`，`detail` 不含 secret/ciphertext（轮换仅记录 `secret_rotated: true`）。
- 测试：新增 9 条无数据库单测（AES-GCM 往返与随机 nonce、篡改/错误密钥拒绝、last4 与 JWT 派生确定性、配置解析与 prod 必填、provider code/name、channel base_url/weight、key label/secret/priority 与删除守卫、label LIKE 转义、PATCH `expires_at` 缺省/null 区分），既有 49 条保持通过。

## 渠道认证配置（REQ-020 / REQ-027）

- 迁移 `0018_channel_auth_config.sql`：`providers`/`channels` 各增加 `auth_type text NOT NULL DEFAULT 'none' CHECK (none|bearer|api_key_header|query)`、`auth_header_name`、`auth_value_prefix`、`auth_query_name`、`extra_headers jsonb NOT NULL DEFAULT '[]'`、`extra_query jsonb NOT NULL DEFAULT '[]'`，全部带中文注释；`0020_drop_auth_query_default_authorization.sql` 删除 `auth_query_name`/`extra_query`、将既有 `auth_type='query'` 行回退为 `none` 并清空 Header/前缀、把 CHECK 收敛为 `none|bearer|api_key_header`，将列默认值改为 `auth_type='bearer'`、`auth_header_name='Authorization'`、`auth_value_prefix='Bearer '`，并回填既有 `bearer` 空 Header 行为 `Authorization` / `Bearer `；`0001~0019` 未改动。
- 模块：`modules/channels/auth.rs` 提供 `AuthConfig`（响应，基础四字段全部序列化，未设置为空字符串/空数组；`service_account_email`/`service_account_token_uri`/`service_account_scope` 非空时序列化，空值省略保持既有响应形状）、`AuthConfigInput`（`deny_unknown_fields`，字段均可选，缺省 `bearer + Authorization + "Bearer "`）、`validate()` 与纯校验函数；REQ-039 起仅渠道的 DTO、repository、service 复用该模块。channel 列表、详情、创建与更新响应含 `auth_config`，不再包含 `auth_query_name`/`extra_query`（请求命中未定义字段返回 `400`）；provider 响应不含 `auth_config`。
- 语义（REQ-039 起）：供应商不再保存认证配置；`POST /channels` 未传 `auth_config` 时使用渠道默认 `bearer + Authorization + "Bearer " + []`，显式传入则使用传入值；`PATCH /channels` 的 `auth_config` 为整体替换，供渠道列表「认证配置」操作调用。
- Service Account 认证（0057）：`auth_type='service_account'` 用于 Google Service Account 私钥自动换取 OAuth2 access token（Vertex AI 等）；`auth_config` 增加可选 `service_account_email`（PEM 私钥时必填，JSON 密钥可留空取 `client_email`）、`service_account_token_uri`（缺省取密钥 JSON 或 `https://oauth2.googleapis.com/token`）、`service_account_scope`（缺省 `https://www.googleapis.com/auth/cloud-platform`）；私钥/完整 Service Account JSON 仍作为渠道密钥加密存储在 `channel_keys.secret_ciphertext`，不在 `auth_config` 或审计中返回；迁移 `0057_service_account_auth.sql`（幂等）为 `channels` 新增上述三列并把 `channels_auth_type_check` 扩展为 `none|bearer|api_key_header|service_account`。
- 校验：`auth_type` 仅 `none`/`bearer`/`api_key_header`/`service_account`；`bearer`/`service_account` 的 Header 缺失/空白规范化为 `Authorization`，`auth_value_prefix` 缺省 `"Bearer "` 且显式空字符串保留；`api_key_header` 要求 1~100 字符 HTTP token 字符集 Header 名（前缀缺省空）；`none` 清空 Header 与前缀；`auth_value_prefix` ≤64 且不含 CR/LF；`extra_headers` ≤20 项、`name` 1~100、`value` 1~500、同列表不区分大小写唯一且不含控制字符；`service_account_email` ≤320 且为合法邮箱、`service_account_token_uri` ≤255 且为 http(s) URL、`service_account_scope` ≤1000 且不含控制字符；非 service_account 类型忽略并清空这三个字段；非法统一 `400 invalid_request`。
- 首个密钥：`POST /channels` 接受可选 `initial_secret`（trim 后 8~16384）；与渠道同事务插入 `channel_keys`（`label='default'`、`weight=1`、`status='active'`、AES-256-GCM 密文 + `secret_last4`），写 `channel_created` 与 `channel_key_created` 审计（不含 secret），失败整体回滚；非法 `initial_secret` 在开事务前返回 `400`，不创建渠道。响应 `key_count=1`，`initial_secret` 不进入 `ChannelSummary`。
- 测试：认证单测覆盖默认 bearer 模板与 bearer 空 Header 规范化、service_account 字段规范化/边界、认证类型必填矩阵、前缀边界、额外参数上限/大小写唯一/控制字符、输入未知字段（含 `auth_query_name`/`extra_query`）与响应 JSON 形状、provider/channel DTO 的 `auth_config` 与 `initial_secret`，既有测试保持通过。


## 模型归属方绑定与渠道解耦（REQ-039）

- 迁移 `0030_model_provider_binding.sql`（`0001~0029` 未改动，全部新增/变更列与表带中文 COMMENT）：`model_aliases` 增加可空 `provider_id uuid REFERENCES providers(id)`、索引 `model_aliases_provider_idx`，按 `lower(owned_by)=lower(providers.code)` 优先、再按 `lower(owned_by)=lower(providers.name)` 回填，未匹配保持 NULL；`providers` 删除 `auth_type`/`auth_header_name`/`auth_value_prefix`/`extra_headers`；`channels` 删除 `provider_id`（显式删除 `channels_provider_name_key`/`channels_provider_idx`）并建非唯一索引 `channels_name_lower_idx (lower(name))`，允许同名渠道，既有渠道 `auth_config`/密钥保留。
- 供应商：DTO/校验/仓储/服务/响应移除 `auth_config`（`POST/PATCH` 传 `auth_config` 因 `deny_unknown_fields` 返回 `400`）；删除守卫改为 `model_aliases.provider_id` 引用计数（引用返回 `409`，不再检查渠道），并保留 FK 23503 兜底；`ProviderSummary` 移除 `channel_count`/`auth_config`；审计 payload 不再包含认证配置。
- 渠道：Create/Update DTO 移除 `provider_id`（传则 `400`），列表查询去 `provider_id` 过滤；响应无 `provider_id/provider_code/provider_name`；不再 join providers、不校验供应商存在与同供应商重名；省略 `auth_config` 时默认 `bearer/Authorization/"Bearer "/[]`；密钥池逻辑不变。
- 模型：Create 必填 `provider_id`（不存在返回 `400 provider_not_found`），Update 可选 `provider_id`；移除 `owned_by` 输入（传则 `400`）；service 查 `providers.name` 写入 `owned_by`；响应/列表/审计返回 `provider_id`/`provider_name`/`owned_by`；`count`/列表 query 使用 `LEFT JOIN providers`，历史 NULL 模型 `provider_name` 为空串。
- 路由目标与试算：路由目标校验不变（不限制渠道与供应商关系）；`RouteTargetSummary.provider_code` 改为 `model_aliases.provider_id` 关联供应商派生（未绑定空串）；计费试算 `provider_for_alias` 亦改为读取 `model_aliases.provider_id`（不再从渠道读取）。
- 测试：`tests/req039_binding.rs` 覆盖 0030 列/FK/索引/注释、code 优先/name 回填/未匹配 NULL、幂等重跑、同名渠道、渠道默认/自定义认证、拒绝 `provider_id`/`owned_by`/`auth_config`、模型绑定与切供应商同步 `owned_by`、跨供应商同渠道多模型路由目标、历史未绑定模型路由目标、供应商删除守卫（被模型别名引用 409/未引用 204）。

## 用量映射协议维度（REQ-040）

- 迁移 `0031_usage_mapping_protocol.sql`（`0001~0030` 未改动，可幂等重跑；新增/变更列带中文 COMMENT）：`route_targets` 增 `protocols text[] NOT NULL DEFAULT ARRAY['openai_chat']` + 非空/协议白名单子集 CHECK + GIN 索引 `route_targets_protocols_gin_idx`；`channels` 增 `protocol_base_urls jsonb NOT NULL DEFAULT '{}'` + object CHECK；`usage_mappings` 增 `protocol_code`，先建 `(protocol_code,item_code)` 部分唯一索引，按 provider code → 默认协议将 provider 作用域行迁移为协议模板（冲突保留较新行），删除剩余 provider 行与 `provider_id` 列/FK/旧索引/旧 CHECK，重建 `protocol_code`/`alias_id` 二选一 CHECK，并种子全部 20 个协议模板（内容与 `templates.rs` 一致，`ON CONFLICT ... WHERE protocol_code IS NOT NULL DO NOTHING`）。
- 共享协议清单：`modules/protocols.rs` 定义 20 项协议白名单（`openai_chat` 默认）、`protocol_is_valid` 与展示标签；`templates.rs` 改为协议键模板。
- 路由目标：`Create/Update DTO` 增 `protocols: Option<Vec<String>>`（create 默认 `["openai_chat"]`；去重保序、非空且白名单校验，非法 400）；响应/列表含 `protocols`；审计 detail 含 `protocols`。
- 渠道：`Create/Update DTO`、响应、列表与审计均含 `protocol_base_urls`（JSON 对象；键须协议白名单，值 http(s) URL ≤255；缺省/空对象 `{}`；非法 400）；不改 `base_url` 语义。
- 映射：见上「用量映射（REQ-040 协议维度）」与下方「标准协议用量映射（REQ-048）」；`provider_id` 传参 400；协议模板/alias 覆盖二选一；REQ-048 起协议模板仅接受 7 个标准协议，厂商协议按回退表复用标准模板。
- 试算与默认汇率源：见上「计费引擎与试算」与设置表 `fx_provider_url` 默认 `https://open.er-api.com/v6/latest/USD`；显式 PATCH 空串仍表示未配置。
- 测试：`tests/req040_protocols.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖迁移 0031 升级回填/冲突保留/旧列索引清理/协议模板种子全量比对/幂等重跑、全新库迁移两次幂等；HTTP 端到端覆盖路由目标协议集合（默认/多协议/校验/PATCH/审计）、渠道 `protocol_base_urls`（默认/回显/列表/校验/审计）、映射模板/作用域/apply-template 幂等/provider_id 拒绝、试算同 alias 多协议默认与显式 protocol/alias 覆盖优先/无路由默认/无副作用、默认汇率源 URL 与空串清空。

## 时段规则库（REQ-044）

- 迁移 `0032_billing_schedules.sql`（`0001~0031` 未改动，可幂等重跑；全部表/列中文 COMMENT）：新建 `billing_schedules`（`id` PK、`name`（`lower(name)` 唯一索引）、`description`、`timezone` 默认 `Asia/Shanghai`、`holiday_calendar` 默认空串、`rules jsonb`、`created_by`/`updated_by`、`created_at`/`updated_at`）；种子内置规则 `DeepSeek 分时（工作日高峰）`（`Asia/Shanghai`、空节假日日历、0032 初始 3 条规则 `peak-am` 工作日 09:00-12:00 10000bp、`peak-pm` 工作日 14:00-18:00 10000bp、`off-peak` 无条件 5000bp，不写 holiday 条件；`WHERE NOT EXISTS` 幂等；0033 更新为仅高峰 2 条 `peak-am`/`peak-pm` 20000bp、无 `off-peak`，描述为「高峰 2 倍（工作日 09:00-12:00、14:00-18:00），其余时段按基础价（空闲价）1×」）；`model_prices` 增 `schedule_id uuid REFERENCES billing_schedules(id)`（可空），按 `(timezone, holiday_calendar, rules)` 规范化 JSON 去重回填既有非空内嵌 `schedule.rules` 为命名规则（`模型 <alias> 时段规则`，重名追加序号）并关联，空 `{}`/空 rules 保持 `NULL`，随后删除 `model_prices.schedule` 列；`config_revisions` 白名单/触发器扩展至 `billing_schedules`（11 张配置表）。
- 模块：`modules/billing_schedules/{mod,dto,validation,repository,service,error}.rs` + `api/routes/admin/billing_schedules.rs`，挂 `/api/admin/v1/billing-schedules`；`GET` 要求 `RequireScheduleRead`（super_admin/admin/finance 可读），`POST`/`PATCH`/`DELETE` 要求 `RequireScheduleManage`（super_admin/finance；普通 admin `403 forbidden`）。
  - `GET /api/admin/v1/billing-schedules`：`{items:[{id,name,description,timezone,holiday_calendar,rules,used_by_count,created_at,updated_at}]}`，按 `name` 升序；`used_by_count = count(model_prices where schedule_id=id)`。
  - `POST /api/admin/v1/billing-schedules`：`{name,description?,timezone?,holiday_calendar?,rules}` → 201 返回规则对象；`name` trim 后 1~64 字符且 `lower(name)` 唯一（重名 `409 schedule_name_exists`）；`timezone` 1~64 非空 IANA 简单格式（默认 `Asia/Shanghai`，非法 `400 invalid_request`）；`holiday_calendar` ≤32（默认空串）；`description` ≤500；`rules` 必须为 1~20 条规则数组（复用价格时段校验：`multiplier_bp` 0..=1000000、`key` ≤64、`when` 键仅 `days/time/holiday`、`days`/`time` 格式、`holiday ∈ exclude|only|ignore`、`applies_to ∈ sale|cost|both`；不要求兜底规则（仅高峰 1~2 条或空 `when` 均合法，未命中任何规则按基础价 1×），非法 `400 invalid_schedule`）。
  - `PATCH /api/admin/v1/billing-schedules/{id}`：部分更新 `name/timezone/holiday_calendar/rules/description`（至少一项，校验同上）；不存在 `404`；重名 `409 schedule_name_exists`。
  - `DELETE /api/admin/v1/billing-schedules/{id}`：不存在 `404`；被 `model_prices.schedule_id` 引用返回 `409 schedule_in_use`（message 含引用数量）；成功 `204`。
  - 审计 `billing_schedule.create/update/delete`（`target_type='billing_schedule'`，payload 含 `name/timezone/holiday_calendar/changed_fields/rule_count/rule_keys`）；写操作触发 `config_revisions`。
- 模型价格（REQ-044 起 `schedule` 改为只读解析结果，单源为 `billing_schedules`）：
  - 请求体 create `{alias_id,currency?,tier_scheme?,schedule_id?,items}`；update `{currency?,tier_scheme?,schedule_id?,items?}`，其中 `schedule_id` 缺省=不改、显式 `null`=清除、UUID=切换；引用的 `schedule_id` 不存在返回 `400 schedule_not_found`；请求体仍传内嵌 `schedule`（非 null 字段）返回 `400 invalid_request`（message 提示已迁移为 `schedule_id`）。
  - 响应 `ModelPriceSummary` 增 `schedule_id`、`schedule_name`，保留 `schedule` 为 `LEFT JOIN billing_schedules` 解析出的 `{timezone,holiday_calendar,rules}`（无则 `{}`）；列表/详情与试算取价同样 join 组装，计价引擎不变；审计 `model_price_created/updated` payload 含 `schedule_id`/`schedule_name`。
- 测试：`tests/req044_schedules.rs`（隔离库，`MF_TEST_DATABASE_URL` 设置时运行）覆盖 0032 升级回填/去重/空值 NULL/种子/唯一索引/注释/触发器/config_revisions/幂等重跑与全新库 1..32 两次幂等，时段规则 CRUD/校验/权限 403/重名 409/引用删除 409/审计、价格 `schedule_id` 设置/切换/清除/缺省保持/不存在/内嵌拒绝/审计、规则库驱动试算高峰与空闲倍率等价及规则修改即时生效；既有 `req035_services.rs`/`req036_preview.rs`/`migrations_req035.rs` 同步适配。

## 模型、路由、价格与分组

- 模块：`modules/models/{mod,dto,repository,service,validation}.rs`、`modules/route_targets/…`、`modules/prices/…`、`modules/groups/…`；路由 `api/routes/admin/{models,route_targets,prices,groups}.rs`，targets 与 prices 路由分别 nest 到 `/api/admin/v1/models` 相关路径，groups 挂 `/api/admin/v1/groups`；全部要求 `AdminAuth`（任意 active 管理员）。
- 价格（REQ-035 新结构，REQ-044 时段引用迁移）：`GET/POST /api/admin/v1/models/prices`、`GET/PATCH/DELETE /api/admin/v1/models/prices/{id}`（同时保留 `/api/admin/v1/prices[/{id}]` 兼容旧地址）；响应 `ModelPriceSummary = {id,alias_id,alias_name,currency,tier_scheme,schedule,schedule_id,schedule_name,items:[{id,item_code,per_units,prices,cost_prices,cost_mode,cost_mapping,status}],created_at,updated_at}`；列表批量 `WHERE price_id = ANY($1)` 取明细避免 N+1。
- 价格请求体：create `{alias_id,version_id?,currency?,tier_scheme?,schedule_id?,items}`（items 必填非空）；update `{version_id?,currency?,tier_scheme?,schedule_id?,items?}`（至少一项；`version_id` 为可选兼容守卫，存在时必须等于该价格所属版本 id，不匹配返回 `400 invalid_request`，省略照常按 price id 更新；提供 `items` 时事务内全量删除后重建，未提供保持；仅提供 `tier_scheme` 时按新生效 levels 重新校验现有 `model_price_items` 的 `prices`/`cost_prices` 键覆盖，不通过返回 400 并回滚——BUG-037）；`currency` 仅 `CNY`/`USD`（其他或空串 `400 invalid_currency`），缺省 CNY；`tier_scheme` 默认 `{"levels":[]}`，非空时最后必须默认档 `when:{}`，level key 唯一，条件键仅 `context/pixels/resolution/service_tier`；`schedule_id` 引用 `billing_schedules`（不存在 `400 schedule_not_found`；内嵌 `schedule` 请求字段返回 `400 invalid_request`）；`rules` 校验复用至 `billing_schedules`（1~20 条，不要求兜底规则，`multiplier_bp` 0..=1000000，`days`/`time`/`holiday` 按设计校验，`applies_to ∈ sale|cost|both`）；`items` 的 `item_code` 必须存在且不重复、`per_units` 1..=1e9（默认 1,000,000）、价格/成本键须覆盖所有 level 或 `default`（无档位时必须有 `default`）、值 0..=1e15、`cost_mode ∈ computed|mapped`（mapped 需 `{sources,currency}`）；`alias_id` 重复 `409`；未知字段由 `deny_unknown_fields` 拒绝；校验失败 `400`。
- 迁移 `0012_models_routes_prices.sql`：新增 `model_aliases`（`UNIQUE lower(name)`、`status` CHECK、status 索引）、`route_targets`（`alias_id`/`channel_id` 外键、`priority`/`weight` 0~1000、`transform IN ('passthrough','canonical')`、`capabilities text[]`、`UNIQUE(alias_id, channel_id, lower(upstream_model))`、alias/channel 索引）、`model_prices`（`alias_id UNIQUE` 外键、`currency` 3 位、十个价格字段与 `per_request` 非负 CHECK、`tiers jsonb`、currency 索引）与 `groups`（`UNIQUE lower(name)`、`multiplier_bp 1..=100000` CHECK、status 索引），全部表/列带中文注释；`0001~0011` 未改动，不建 usage 表。
- 接口（19 个）：`GET/POST /models`、`GET/PATCH/DELETE /models/{id}`（REQ-039：创建必填 `provider_id`，不存在返回 `400 provider_not_found`；更新可选 `provider_id`；拒绝 `owned_by` 输入（`400`）；`owned_by` 自动取供应商名称；REQ-045 起 items/详情含 `is_listed` 与 6 个模型能力字段，`target_count` 保留；keyword 匹配 name/owned_by；存在路由目标或价格行删除 `409`）；`GET/POST /models/{id}/targets`、`PATCH/DELETE /models/{id}/targets/{target_id}`（列表 `{items}` 含 `channel_name`/`provider_code`（取自模型别名绑定的供应商，未绑定为空串）/`channel_status`/`protocols` 并按 priority 升序；REQ-040 起 `protocols` 为上游协议有序数组，创建默认 `["openai_chat"]`，非空且每项须在 20 项协议白名单（非法 `400`），PATCH 可改，审计 payload 同步；不限制渠道与供应商关系；创建时别名/渠道不存在或不合法 `400`；跨别名或不存在 `404`）；`GET/POST /prices`、`GET/PATCH/DELETE /prices/{id}`（alias 不存在 `400`、同别名重复 `409`）；`GET/POST /groups`、`GET/PATCH/DELETE /groups/{id}`。分页统一 `{items,total,page,page_size}`（沿用既有校验：page ≥1、page_size 1~100）；keyword 使用 ILIKE + LIKE 转义（`modules/common.rs::like_pattern`）。
- 校验（纯函数 + 单测）：模型名/上游模型名 trim 后 1~128 字符、字符集 `[A-Za-z0-9._:/-]`；`description` ≤500；`priority`/`weight` 0..=1000（默认 100/1）；REQ-052 起 `transform`/`capabilities` 已移除（旧字段请求 `deny_unknown_fields` 返回 `400`）；`multiplier_bp` 1..=100000、分组名 1..=64。
- 单位与语义（REQ-035 起）：价格明细在 `model_price_items` 中，`prices`/`cost_prices` 为 `level_key|default -> 定价币种 micro 整数`（每 `per_units`；token 类默认 `per_units=1_000_000`，张/秒/次 `1`），`cost_mode=computed` 用成本价、`mapped` 用 `cost_mapping`；`multiplier_bp` 为万分比（`10000 = 1.0×`）。`priority` **数值升序 = 优先级从高到低**，同优先级内按 `weight` 加权（ADR-001 §5.2）。
- 迁移 `0028_billing_catalog_prices.sql`：`model_prices` 增加 `tier_scheme`/`schedule`，旧 10 个固定价格列 + `per_request` 回填为 6 条 `model_price_items`（`text_input/text_output/cache_read/cache_write_m/reasoning_output/request`，全量生成含 0 价）后删除旧列与 `tiers`；旧 `/prices` 固定列 DTO/代码/测试已删除。
- 审计动作 `model_alias_created/updated/deleted`、`route_target_created/updated/deleted`、`model_price_created/updated/deleted`、`group_created/updated/deleted`（共 12 个），`target_type` 分别为 `model_alias`/`route_target`/`model_price`/`group`，全部携带 `request_id` 与 `ip_address`，`detail` 含关键字段摘要与 `changed_fields`（价格仅存 alias/currency/item_count 等摘要，不存大 JSON）。
- 错误语义：校验失败 `400`、资源不存在 `404`、唯一冲突（23505）/删除守卫（alias 有路由目标或价格行，显式检查 + FK 23503 兜底）`409`；响应价格字段均为整数。

## 用量日志、仪表盘与报表（REQ-011）
- 模块：`modules/usage/{mod,dto,validation,repository,service}.rs`（**纯只读**，无 INSERT/UPDATE/DELETE、不写审计）；路由 `api/routes/admin/usage.rs` 与 `api/routes/portal/usage.rs`，分别挂 `/api/admin/v1/usage`（`AdminAuth`）与 `/api/portal/v1/usage`（`PortalAuth`），共 8 个 GET 端点。
- 迁移 `0013_usage_logs.sql`：新增 `usage_requests`（`request_id` UNIQUE、`tenant_id` FK、key/channel/user 快照列无外键、`status IN ('success','error','canceled')`、13 类 `error_class` CHECK、6 项非负 token、`cost_micro`/`upstream_cost_micro` 非负、`currency` 3 位、`price_snapshot`/`raw_usage` jsonb、`estimated`、`ttft_ms`/`duration_ms`/`attempt_count` CHECK、`error_message`、`created_at`；6 个索引）与 `usage_attempts`（`UNIQUE(request_id, attempt_index)`、`status IN ('success','error')`、同 13 类 `error_class`、无到 `usage_requests` 的 FK、2 个索引），全部表/列带中文注释；`0001~0012` 未改动。
- 池与只读：`UsageService::new(state)` 固定 `state.db.reader().clone()`（`DB_REPLICA_URL` 未配置时由 `mf-store` 回退 primary 并输出一次告警）；本模块不触碰 `writer()`。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/admin/v1/usage/requests` | 分页列表 `{items,total,page,page_size}`；`?keyword&tenant_id&model&status&key_prefix&from&to&page&page_size`；items 含 `tenant_name`/key 快照/模型/状态/tokens/成本/耗时/`attempt_count`/`created_at`，按 `created_at DESC, request_id DESC` |
| GET | `/api/admin/v1/usage/requests/{request_id}` | 详情（列表全部字段 + `price_snapshot`/`raw_usage`/`client_ip`/`user_agent`/`has_time_schedule`〔按 `usage_requests.version_id` 对应 `model_prices.schedule_id IS NOT NULL` 派生，用于前端判断是否展示时段规则行〕）+ `attempts[]`（按 `attempt_index` 升序）；不存在 `404` |
| GET | `/api/admin/v1/usage/overview` | KPI totals + `days[]`（UTC 日界，含 `cost_micro`/`upstream_cost_micro`/`profit_micro`，仅含有数据日期升序）+ `channels[]`（按渠道聚合 Top 20：请求/成功/失败、`avg_ttft_ms`/`avg_duration_ms`、tokens、成本/上游成本/毛利）；`?from&to`，默认今天（Asia/Shanghai 00:00~24:00） |
| GET | `/api/admin/v1/usage/report` | 维度聚合 `{items,total,page,page_size}`；`?from&to&tenant_id&model&group_by=key|tenant|model|channel&page&page_size`，默认 `group_by=key`、近 30 天；`model` 精确过滤模型 |
| GET | `/api/portal/v1/usage/requests` | 同 admin 列表（无 `tenant_id` 参数），固定本租户并按成员可见性收敛 |
| GET | `/api/portal/v1/usage/requests/{request_id}` | 详情 + attempts（含 `client_ip`/`user_agent`，管理端/门户请求详情均展示来源 IP 与 User-Agent）；跨租户或成员不可见均 `404` |
| GET | `/api/portal/v1/usage/overview` | KPI + days（本租户 + 可见性），默认今天（Asia/Shanghai 00:00~24:00） |
| GET | `/api/portal/v1/usage/report` | 聚合；`?from&to&model&group_by=key|model&page&page_size`（默认 key），默认近 30 天；`model` 精确过滤模型 |

- 参数与校验：`from`/`to` 为 RFC3339（必须带时区），`from > to` 或跨度 >366 天 → `400`；`page` ≥1、`page_size` 1..=100（默认 20，越界 `400`）；`status ∈ {success,error,canceled}` 非法 `400`；`tenant_id`（仅 admin）非法 UUID `400`；`keyword` 用 `like_pattern` 转义后 ILIKE 匹配 `request_id`/`key_prefix`/`key_name`；`model`/`key_prefix` 精确匹配。`requests` 不设默认时间窗（均可省略；仅传 `from` 时 `to = now`）。
- 默认时间窗（REQ-043）：admin 与 portal 的 `overview` 共用 `overview_inner`，`from`/`to` 均未传时默认「今天（Asia/Shanghai，固定 UTC+8）00:00:00 ~ 次日 00:00:00」，按 `usage_requests.created_at`（UTC timestamptz）比较；闭区间 SQL 取 `to = 次日零点 - 1 微秒`，即包含当天 23:59:59.999999、排除次日 00:00:00。显式 `from`/`to` 原样生效；仅传 `from` 时 `to = now`，仅传 `to` 时 `from = now - 7 天`（沿用既有补全）。`report` 默认仍为近 30 天。
- 聚合口径（全部基于 `usage_requests`，一次请求一行）：`requests=count(*)`，`success_count/error_count/canceled_count` 为 `FILTER (status=...)` 计数；`success_rate = success_count / requests`（空为 `0.0`）；tokens 为各列 `sum`（`prompt_tokens`/`completion_tokens`/`cache_write_tokens`/`cached_input_tokens`/`total_tokens`，REQ-043 起 overview 增 `cache_write_tokens`/`cached_input_tokens`，admin 与 portal 共用）；`cost_micro=sum(cost_micro)`、`upstream_cost_micro=sum(upstream_cost_micro)`、`profit_micro = cost_micro.saturating_sub(upstream_cost_micro)`（admin overview 保留不变）；`avg_ttft_ms = round(avg(ttft_ms) FILTER (status='success' AND ttft_ms IS NOT NULL))`（空→0）、`avg_duration_ms = round(avg(duration_ms))`（空→0）；空库返回全 0 且 `days: []`，不报错。
- `days[]` 与 `channels[]` 补充口径：`day.profit_micro = sum(cost_micro) - sum(upstream_cost_micro)`；`channels[]` 仅统计已分配到渠道的请求（`channel_id IS NOT NULL`，未进入渠道的路由/能力校验失败请求不归属任何渠道），按 `channel_id` 分组，`channel_name` 优先取请求快照、空值回退 `channels.name`、仍为空才归一为「未知渠道」，`avg_ttft_ms` 仅统计成功且非空 `ttft_ms`（无样本为 `null`），来源 `usage_requests` 快照字段。
- 单位：token 为非负整数；成本/毛利为整数微货币单位（1e-6 货币）；延迟与耗时均为毫秒整数；`days[].date` 为 `YYYY-MM-DD`（UTC 日界，`created_at AT TIME ZONE 'UTC'`）。
- 报表维度：`key` 按 `(key_id, key_prefix)` 分组、`key_name = max(key_name)`（快照名随改名变化时的简化口径）；`tenant` 按 `tenant_id` + `tenants.name`；`model` 按 `model`；`channel` 按 `(channel_id, channel_name)`。排序固定 `cost_micro DESC, requests DESC, 维度值 ASC`。报表项用 `skip_serializing_if` 省略非当前维度字段（`key_id` 为空的分组以 `key_prefix=''` 归组，`key_id` 字段省略）。
- portal 可见性：owner 可见本租户全部请求；member 仅可见当前 `virtual_keys` 中 `created_by=me OR assigned_user_id=me` 的 key 对应的 `key_id`（与 REQ-019 一致）；被硬删 key 的历史用量对 member 不可见（owner 仍可见）；overview/list/report/detail 均按同一 `tenant_id + viewer` scope 过滤，不可见/跨租户详情 `404`。无 token 或 admin token → `401`。
- 测试：无数据库单测覆盖时间范围默认（含 Asia/Shanghai 今天边界）/上限、from>to/非法日期、admin/portal group_by、`profit_micro` 饱和、`success_rate` 空/半、分页边界、keyword LIKE 转义、status 白名单；`tests/req043_usage_billing.rs`（隔离库，`MF_TEST_DATABASE_URL` 设置时运行）覆盖 overview 缓存字段聚合、默认今天边界与显式范围、成员/owner scope（overview/list/report/detail 与越权 404）、admin overview 回归。

## 配置版本、审计与系统设置（REQ-012）

- 模块：`modules/audit/{mod,dto,repository,service}.rs`（审计查询，只读）、`modules/config_revisions/…`（配置版本查询，只读）、`modules/settings/…`（设置读写 + portal 行为开关）；路由 `api/routes/admin/{audit,config_revisions,settings}.rs`，挂载到 `/api/admin/v1/audit-logs`、`/api/admin/v1/config/revisions[/latest]`、`/api/admin/v1/settings`。
- 迁移 `0014_config_revisions_settings.sql`：新增 `config_revisions`（`id bigserial` PK = 单调 revision、`table_name` CHECK 于配置表白名单、`op IN ('insert','update','delete')`、`row_id`/`summary`/`author_type`/`actor_id`/`detail jsonb`/`created_at`，`(created_at DESC, id DESC)` 与 `(table_name, created_at DESC)` 索引）与 `system_settings`（`key` PK、`value jsonb`、`updated_by`、`created_at`/`updated_at`），全部表/列带中文注释；补建 `audit_logs` 的 `(created_at DESC)`、`(action, created_at DESC)`、`(target_type, target_id)` 索引（`IF NOT EXISTS`）；`0001~0013` 未改动。
- 触发器：`mf_bump_config_revision()` 挂在 `providers`/`channels`/`channel_keys`/`model_aliases`/`route_targets`/`model_prices`/`groups`（0014）、`billing_items`/`usage_mappings`/`model_price_items`（0028 扩展白名单）以及 `billing_schedules`（0032/REQ-044 扩展白名单，共 11 张配置表）的 `AFTER INSERT OR UPDATE OR DELETE FOR EACH ROW` 上（`trg_<table>_config_revision`），每次写入同一事务内追加一行 `config_revisions`（`op = lower(TG_OP)`）；`detail` 只保存 `new_id`/`old_id`，**不复制** secret/ciphertext/hash 等敏感列；事务回滚时版本行一同回滚，既有 REQ-009/010 写路径无需改造即自动产生版本。
- 池：审计与配置版本查询固定 `DbPools::reader()`；设置读写与 portal 开关读取固定 `DbPools::writer()`（primary，读己之写、无缓存）。

| 方法 | 路径 | 鉴权 | 说明 |
|------|------|------|------|
| GET | `/api/admin/v1/audit-logs` | `RequireAuditRead`（super_admin/admin/finance） | 分页列表 `{items,total,page,page_size}`；`?action&target_type&target_id&actor_type&actor_id&from&to&page&page_size`；items 含 `actor_name`（`actor_type='admin'` 联查 `admin_users.username`）、`detail`、`request_id`、`ip_address`，按 `created_at DESC, id DESC`；读不写审计 |
| GET | `/api/admin/v1/settings` | `AdminAuth`（按角色过滤） | `{items:[{key,value,type,description,default_value,updated_by,updated_at}]}`；按白名单顺序，未落库返回默认值与 `updated_at:null`；super_admin/admin 返回全部，finance 仅返回 `platform_name` 与 `fx_*`，operations 仅返回 `platform_name` |
| PATCH | `/api/admin/v1/settings` | `RequireSuperAdmin` | 局部更新 `{"values":{"<key>":<json>}}`；校验全部通过后事务内只对**实际变化**的键 upsert 并写审计 `settings.update`，返回更新后全部设置；无实际变化时不 upsert、不写审计，仍返回 200 最新设置；普通 admin `403 forbidden` |
| PATCH | `/api/admin/v1/fx/settings` | `RequireFxManage`（super_admin/finance） | 仅允许 `values` 中的 `fx_*` 键，复用设置校验/审计与返回结构；非 `fx_*` 键 `400`，admin/operations `403` |
| GET | `/api/admin/v1/config/revisions` | `RequireConfigRead`（super_admin/admin） | 分页列表；`?table_name&from&to&page&page_size`（`table_name` 白名单外 `400`），按 `created_at DESC, id DESC`；items 含 `id/table_name/op/row_id/summary/author_type/detail/created_at` |
| GET | `/api/admin/v1/config/revisions/latest` | `RequireConfigRead`（super_admin/admin） | `{revision,table_name,op,summary,created_at}`；空库 `{revision:0, 其余 null}`，不报错 |

- 设置白名单（`type` 为响应字段，写入 JSON 类型必须匹配；未知键/类型错/空串/超长均 `400 invalid_request`，空 `values` 也 `400`）：

| key | type | 默认 | 校验 | 行为 |
|-----|------|------|------|------|
| `platform_name` | string | `模渡` | trim 后 1..=64 字符 | 管理端展示平台名（前端回退「模渡」） |
| `portal_registration_enabled` | boolean | `true` | JSON bool | `false` 时 `POST /api/portal/v1/auth/register/tenant` 与 `/register/member` 返回 `403 registration_disabled`；`GET /api/portal/v1/auth/registration-info` 返回 `registration_enabled:false` |
| `portal_invite_enabled` | boolean | `true` | JSON bool | `false` 时 `POST /api/portal/v1/tenant/member-invites` 返回 `403 invites_disabled` |
| `fx_markup` | json | `{"default_bp":200,"by_currency":{}}` | 对象，键仅 `default_bp`（0..=100000 整数）与 `by_currency`（3 位大写币种 -> 同范围整数），至少一项 | 汇率换算成本加价（万分比）；`effective_rate = market_rate × (1 + bp/10000)` |
| `fx_provider_url` | string | `"https://open.er-api.com/v6/latest/USD"` | 空或 `http(s)://` 且无空白、≤255 字符 | 实时汇率源（抓取由 REQ-038 worker 使用）；默认免费 USD 基准 rates JSON（含 CNY）；显式 PATCH 空串表示未配置 |
| `fx_refresh_seconds` | int | `600` | 整数 ≥60 | 汇率抓取周期（秒） |
| `fx_stale_seconds` | int | `3600` | 整数 ≥60 且不得小于生效的 `fx_refresh_seconds` | 汇率过期告警阈值（秒）；与 `fx_refresh_seconds` 的跨字段校验在 PATCH 事务内按提交值/已有值/默认值判定 |
| `fx_manual_rates` | json | `{}` | 对象，3 位大写币种 -> 正数（>0） | 手动覆盖汇率，优先于自动抓取 |
| `platform_rate_limit_enabled` | boolean | `true` | JSON bool | 平台默认限流开关；开启时未命中租户限流规则的请求使用平台默认值，关闭时不限流 |
| `platform_default_rpm_limit` | int | `100` | 整数 1..=1000000 | 平台默认租户 RPM；仅在开关开启且请求未命中租户/模型规则时生效 |
| `platform_default_tpm_limit` | int | `1000000` | 整数 1..=1000000000 | 平台默认租户 TPM；仅在开关开启且请求未命中租户/模型规则时生效 |

- 审计：`PATCH /settings` 写入 `settings.update`（`target_type='settings'`、`target_id='platform'`，`detail={changed,before,after}` 仅白名单非敏感值；`changed` 只含提交前后实际不同的键，`before`/`after` 与之一一对应；无实际变化不写审计行），携带 `request_id` 与来源 `ip_address`；读端点不写审计。审计筛选中 `actor_id` 非法 UUID、`from`/`to` 非 RFC3339 或倒置区间、`page_size` 不在 1..=100 均 `400`。
- 迁移 `0051_system_settings_config_revision.sql`：扩展 `config_revisions` 白名单与 `mf_bump_config_revision()`（`system_settings` 以 `key` 作为行标识），`system_settings` 增加 AFTER INSERT/UPDATE/DELETE 触发器；设置变更（含平台默认限流与 `fx_*`）会递增 `config_revision`，网关快照轮询/拉取随之刷新；FX 实际汇率仍由 REQ-038 worker 重算并追加 `fx_rates`/`fx_revision`；`GET /settings` 对未落库键合并默认值返回（`type` 新增 `int`/`json`，与前端 `SettingType` 对齐；`fx_markup` 写入时补全缺省 `default_bp=200`/`by_currency={}`）。
- 租户限流解析顺序：租户+模型规则（精确 `alias_id`）→ 租户级规则（`alias_id IS NULL`）→ 平台默认配置（开关开启时）；规则命中后整组采用该规则（未配置的维度表示该维度不限），不与平台默认值混合。未命中规则且平台开关关闭时租户层不限流；Key 级限额始终独立同时生效。

## 渠道密钥过期邮件提醒（REQ-021）

- 迁移 `0021_channel_key_expiry_reminders.sql`：新增 `channel_key_expiry_reminders`（`id uuid` 主键、`key_id` 外键 `ON DELETE CASCADE`、`expires_at`、`reminded_at` 默认 `now()`、唯一索引 `(key_id, expires_at)`、中文表/列注释）；`0001~0020` 未改动。
- 配置：`CHANNEL_KEY_EXPIRY_REMIND_DAYS`（默认 7，整数 1~365）与 `CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS`（默认 3600，整数 30~86400），非整数或越界 fail-fast 且错误信息包含变量名。
- 模块：`modules/mail` 提供公共纯文本发信 helper（lettre 三种 TLS 模式、10s 超时、可选凭据、多收件人去重、`spawn_blocking` 包装），`modules/email_verification` 复用该 helper 且验证码主题/正文/流程不变；`modules/channel_expiry` 负责到期扫描、收件人查询、邮件组装与发送。
- 扫描范围：`channel_keys.status='active'` 且所属 `channels.status='active'`，`expires_at IS NOT NULL` 且位于 `(now, now + 提醒窗口]`，排除 `channel_key_expiry_reminders` 中同 `(key_id, expires_at)` 的记录，按 `expires_at` 升序；收件人为全部 `status='active'` 管理员邮箱（`lower(email)` 去重、忽略空值），全部合并为一封邮件。
- 邮件内容：主题 `[Model Ferry] 渠道密钥即将过期提醒（N 个）`，正文列出渠道名、密钥标签、末 4 位、到期时间与剩余天数，绝不含明文/密文密钥或 SMTP 凭据；发送成功后才在同一事务写入去重记录（`ON CONFLICT (key_id, expires_at) DO NOTHING`），发送失败不写去重记录。SMTP 未配置时跳过并记日志；发送失败只记日志（后台循环）或返回非 0（CLI）。
- 入口：`mf-admin notify-expiry` 执行一次扫描发送并退出（SMTP 未配置退出 0）；`mf-admin serve` 在 SMTP 已配置时以 `tokio::time::interval` 启动后台扫描（首 tick 立即执行），SMTP 未配置不启动。

## 计费数据模型与配置面（REQ-035）

- 迁移（`0001~0026` 未改动）：
  - `0027_billing_units_micro_cny.sql`：`wallets.balance/frozen/credit_limit`、`quota_ledger.amount/balance_after`、`recharge_orders.amount` ×10000 转 micro-CNY；`quota_ledger` 增 `frozen_delta/frozen_after` 并放宽 CHECK 为 `amount <> 0 OR frozen_delta <> 0`；更新中文列注释。
  - `0028_billing_catalog_prices.sql`：新建 `billing_items`（标准种子 18 项，code 小写 snake_case 唯一）、`usage_mappings`（provider/alias 二选一 CHECK + 部分唯一索引）、`model_price_items`（按 `price_id,item_code` 部分唯一，渠道列预留）；`model_prices` 增 `tier_scheme/schedule`；旧固定价格列回填 6 项明细后删除旧列与 `tiers`；`config_revisions` 白名单与触发器扩展至 10 张配置表；全部中文 COMMENT。
  - `0029_fx_usage_items.sql`：新建 `fx_rates`（append-only，`(base_currency, quote_currency, fetched_at DESC)` 索引）、`holiday_calendar`（date 主键）、`usage_request_items`（行级汇率/换汇成本、网关上下文/上游错误、性能指标列与 9 个索引，见 ADR-007 §8.6）；`usage_requests`/`usage_attempts` 补汇率、上下文与性能列；`tenants` 增 `group_id` 外键与索引；更新 `system_settings` 注释。
- 计量项目录：`modules/billing_items` + `api/routes/admin/billing_items.rs`，`GET/POST /api/admin/v1/billing-items`、`GET/PATCH/DELETE /api/admin/v1/billing-items/{id}`；`code` 仅 `^[a-z][a-z0-9_]{1,63}$` 且按小写唯一（重复 409），`unit`/`category` 枚举校验，PATCH 不允许改 code；被 `usage_mappings` 或 `model_price_items` 引用时删除返回 409；REQ-048 由迁移 0036 新增标准计量项 `video_output_tokens`（视频输出，token/output）；审计 `billing_item.create/update/delete`（含 IP）。
- 用量映射（REQ-040 协议维度，REQ-048 收口标准协议）：`modules/usage_mappings`（含 `templates.rs`）+ `api/routes/admin/usage_mappings.rs`，`GET/POST /api/admin/v1/usage-mappings`、`GET/PATCH/DELETE /api/admin/v1/usage-mappings/{id}`、`GET /api/admin/v1/usage-mappings/templates`、`POST /api/admin/v1/usage-mappings/apply-template`；作用域 `protocol_code`（协议模板）/`alias_id`（模型别名覆盖）二选一（否则 400；移除 `provider_id`，传则 `deny_unknown_fields` 返回 400），按作用域+item upsert（新建 201/更新 200），list 支持 `protocol_code`/`alias_id`/`item_code` 过滤且响应含 `protocol_code`；config 支持简写路径字符串或 `{sources,array,scale_num,scale_den,clamp_min,constant,optional}` 结构校验（未知字段拒绝；`optional:true` 见 REQ-048）；内置模板见下方「标准协议用量映射（REQ-048）」，`GET /templates` 只返回 7 个标准协议模板 `{protocols:[{protocol_code,label,items:[{item_code,config}]}]}`；`apply-template` body `{protocol_code}`（应用到协议模板）或 `{alias_id,protocol_code}`（生成/更新 alias 覆盖），厂商协议按回退表解析标准模板，事务幂等 upsert 并返回 `{applied,protocol_code}`（解析后的标准协议）；审计 `usage_mapping.upsert/delete/apply_template`（detail 含 `protocol_code`/`alias_id`，apply-template 另含 `requested_protocol`）。
- 节假日：`modules/holidays` + `api/routes/admin/holidays.rs`，`GET/POST /api/admin/v1/holidays`（`?year&page&page_size`，按日期升序）、`DELETE /api/admin/v1/holidays/{date}`；日期严格 `YYYY-MM-DD`，重复 409，默认时区 `Asia/Shanghai`；审计 `holiday.create/delete`。
- 汇率查询：`modules/fx` + `api/routes/admin/fx.rs`，`GET /api/admin/v1/fx/rates?page&page_size` 返回 `{current,history,total,page,page_size}`；`current` 为每个币种对最新一条（`DISTINCT ON`），`history` 按 `fetched_at DESC` 分页，空表返回空数组；汇率抓取/写入不在本期。
- 测试：无数据库单测覆盖计量项/映射 config/模板（全部内置模板通过校验）/价格档位与时段/设置 fx 键/节假日/租户 group_id/充值调账 micro 边界；设 `MF_TEST_DATABASE_URL`（可建库的维护库 URL）时额外运行 `tests/migrations_req035.rs`（0001~0026 + 旧数据 → 0027~0029 回填/约束/触发器断言 + 全量迁移器幂等）与 `tests/req035_services.rs`（各模块 CRUD/校验/审计/fx/分组/充值审核/调账/钱包账本 micro 端到端）；未设置时自动跳过。

## 计费引擎与试算（REQ-036）

- 纯库 `crates/mf-billing`（workspace 成员，依赖仅 `serde`/`serde_json`/`chrono`/`chrono-tz`/`thiserror`，无 IO/时钟/随机/浮点）：
  - `mapping`：`compile_mapping` 编译简写/完整映射（`sources` first-non-null、`sign`、`scale_num/den`、`array where+agg`、`constant`、`clamp_min`、REQ-048 `optional`），路径前缀 `usage.`/`request.`/`response.`/`meta.` + 点分字段 + `[n]` 索引；缺失记 `mapping_miss`；`optional:true` 的来源/顶层表达式缺失按 0 计且不记 `mapping_miss`（主正项缺失仍记）。
  - `merge`：`merge_stream_usage` 支持 `last_non_null`（默认，对象递归合并、非空覆盖）与 `sum`（数值累加）。
  - `dimension`/`tier`/`schedule`：内置维度 `context`（`input`+`cache` 的 token 计量项之和）/`pixels`（response → request → `usage.output_tokens*256`）/`resolution`/`service_tier`，支持 `tier_scheme.dimensions` 覆盖（`path`/`product`/`sum_items`/`fallback`/`items`）；有序 levels first-match（`<=/< />/>=/==/in`，多条件 AND，最后默认档 `{}`，`prices[level] ?? prices["default"]`）；时段规则 first-match（IANA 时区默认 `Asia/Shanghai`、星期 `*|mon-fri|sat-sun|单日|数组`、`HH:MM-HH:MM` 可跨夜、节假日 `exclude/only/ignore`、`multiplier_bp`、`applies_to sale/cost/both` 默认 both），时间基准为 `requested_at`。
  - `fx`/`price`：逐行有理数（i128）计算、行级 `round_half_up`；售价行乘时段与分组倍率，成本行不乘分组；`effective = market × (1+bp/10000)`，`amount_cny = round(line × effective)`、`amount_market_cny = round(line × market)`、`fx_cost = amount_cny − amount_market_cny`；成本 `cost_amount_cny = round(cost_line × market)`；CNY 定价 rate=1/markup=0/fx_cost=0；缺汇率 `MissingFx`，溢出 `Overflow`；总额恒等于 Σ 明细行。
  - `Charge`/`ChargeLine` 字段与 ADR-007 §7.1/§8.6 对齐（行级汇率/换汇成本/档位/时段/倍率、`context` 从 `UsageDoc.meta` 复制、`flags`、`mapping_misses`、`warnings`）；费率以十进制字符串序列化（如 `"7.1000000000"`）避免浮点；`Rate` 定点 1e10 对应 `numeric(20,10)`。
  - `ledger`：`plan_ledger(reserve_micro, charge_micro, outcome, request_id)` 生成 reserve/commit/refund 金额与幂等键 `usage:{id}:reserve|commit|refund`（strict 失败/取消/孤儿仅退款、soft 无预留）。
  - `snapshot`：`compile_price_book` 从配置结构编译/校验 `CompiledPriceBook`（币种/档位/时段/价格键覆盖/`per_units`/`cost_mapping`/映射路径/禁用项过滤），供 REQ-037 复用。
  - 测试：`tests/golden.rs` + `tests/fixtures/*.json` 覆盖 OpenAI Chat/Responses/Realtime/Images/Audio、Anthropic、Gemini、Bedrock、DeepSeek 峰谷、Kimi、Qwen、Ark Chat/Seedream 像素档/Wan 分辨率档、Zhipu、MiniMax、OpenRouter cost mapped、xAI、Whisper；`tests/engine.rs` 覆盖映射/维度/档位/时段/FX/分组/边界/账本/合并/序列化往返；`tests/properties.rs` 覆盖确定性、Σ行=总额、fx_cost 不变量、单调、half-up。
- 管理端试算：`modules/billing` + `api/routes/admin/billing.rs`，`POST /api/admin/v1/billing/preview`（`AdminAuth`，任意管理员；只读不写库不审计）：
  - 请求 `{alias_id, usage, request?, response?, protocol?, requested_at?, group_id?, fx_override?:{currency, market_rate, markup_bp?}}`，`usage` 必填对象，`deny_unknown_fields`；REQ-040 移除 `provider_id`（传则 `400`），新增上游协议 `protocol?`（20 项白名单，非法 `400`）。
  - 服务端从 reader 读取 alias、`model_prices`+`model_price_items`+`billing_items`、`usage_mappings`（解析优先级 alias 覆盖 > 协议模板，协议取 body `protocol`，缺省取 alias 首条路由目标 `protocols[0]`（按 priority/created_at/id 排序），无路由回退 `openai_chat`；REQ-048 查询模板前先按 `mapping_protocol_code` 将厂商协议回退为标准协议，响应仍回显请求协议）、`fx_rates` 各币种对最新（文本读取避免浮点；`markup_bp` 按 `system_settings.fx_markup` 的 `by_currency ?? default_bp` 覆盖）、`holiday_calendar`、`groups.multiplier_bp`（未给 `group_id` 为 10000）；`fx_override` 覆盖对应币种汇率并可用时跳过 `fx_rates` 缺行；只读不写库不审计。
  - 返回 `{protocol, charge, level_key, schedule_rule_key, mapping_misses, warnings}`；400 错误码：`invalid_request`、`alias_not_found`、`price_book_not_found`、`invalid_price_book`、`invalid_mapping`、`fx_missing`、`group_not_found`、`calculation_overflow`；非法 JSON/未知字段为 `invalid_request`。
  - 测试：`tests/req036_preview.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行；未设置跳过）覆盖成功试算（档位/时段/节假日/分组/alias 覆盖/协议模板/settings 加价/行级汇率与换汇成本）、与直接调用 `mf-billing` 结果一致、同 alias 多协议默认/显式 protocol 与 alias 覆盖优先、无路由默认 `openai_chat`、传 `provider_id`/非法 `protocol` 400、`fx_override`、错误码矩阵与无副作用断言。

## 模型能力、上架可见性与全局路由目标（REQ-045）

- 迁移 `0033_model_capabilities.sql`（`0001~0032` 未改动，可幂等重跑；中文 COMMENT）：`model_aliases` 新增 `input_modalities text[] NOT NULL DEFAULT ARRAY['text']`、`output_modalities text[] NOT NULL DEFAULT ARRAY['text']`（CHECK 非空、无 NULL 元素、子集 `{text,image,audio,video}`）、`supports_structured_output boolean NOT NULL DEFAULT false`、`supports_tools boolean NOT NULL DEFAULT false`、`max_context_tokens integer`（可空且 >0）、`max_output_tokens integer`（可空且 >0；两者均非空时 `max_output_tokens <= max_context_tokens`）；`model_prices.currency` 增加 CHECK `currency IN ('CNY','USD')` 并将列默认改为 `CNY`，若存在其他币种历史行迁移明确报错提示先人工改为 CNY/USD；种子「DeepSeek 分时（工作日高峰）」更新为仅高峰 2 条（`peak-am`/`peak-pm` 20000bp，无 `off-peak`，幂等且仅在变更时更新）；既有 alias 能力更新继续由 `trg_model_aliases_config_revision` 触发 `config_revisions`。
- 模型能力 API：`POST /api/admin/v1/models` 与 `PATCH /api/admin/v1/models/{id}` 接受 `input_modalities`/`output_modalities`/`supports_structured_output`/`supports_tools`/`max_context_tokens`/`max_output_tokens`/`thinking_enabled`/`reasoning_efforts`/`entry_protocols`（REQ-046 起由多选 `reasoning_efforts` 替代旧单值 `reasoning_effort`，旧字段不再接受；REQ-041 起 `entry_protocols` 为可选对外入口协议多选）；create 缺省输入/输出 `["text"]`、两个 bool `false`、max 缺省为 `1000000`/`128000`（REQ-042 追加：未传或显式 `null` 均取默认）、思考模式缺省 `true`、推理强度缺省全选 `["low","medium","high","xhigh","max"]`（显式 `null` 同缺省）、对外协议缺省三协议全开 `["openai_chat","openai_responses","anthropic_messages"]`；update 为部分更新，`max_context_tokens`/`max_output_tokens` 传 `null` 表示清空、省略保持（列保持可空），`thinking_enabled`/`reasoning_efforts` 省略保持、提供则整体替换为所传非空子集（空数组/`null`/重复值/未知值均 `400 invalid_request`，`null` 不视为清空），`entry_protocols` 省略保持、提供则整体替换为三入口协议非空子集（空数组/`null`/重复值/未知值均 `400 invalid_request`）；校验模态非空、不允许重复（重复 `400 invalid_request`）、保持输入顺序、白名单 `text/image/audio/video`，max 范围 `1..=10_000_000`，合并既有值后 output 不得大于 context，`reasoning_efforts` 非空、每项 ∈ `low/medium/high/xhigh/max`、不重复（非法 `400 invalid_request`）、保持输入顺序，`entry_protocols` 非空、每项 ∈ `openai_chat/openai_responses/anthropic_messages`、不重复（非法 `400 invalid_request`）、保持输入顺序。`ModelAliasSummary`（列表/详情）、门户 `PortalModelSummary` 与审计 payload 含 6 个能力字段、`thinking_enabled`/`reasoning_efforts`/`entry_protocols` 及 `is_listed: bool`（= `target_count > 0`），均不再包含 `reasoning_effort`。
- 上架可见性（REQ-045 D2）：`GET /api/portal/v1/models`（`repository::list_active_portal_models`）条件为 `a.status='active' AND EXISTS (SELECT 1 FROM route_targets rt WHERE rt.alias_id = a.id)`；无路由目标（未上架）或 `disabled` 的模型不返回，加路由目标即出现、删除全部路由目标即隐藏；`PortalModelSummary` 返回 6 个能力字段与 `owned_by = COALESCE(providers.name, model_aliases.owned_by)`（保留 REQ-039）。REQ-042 合并后按 active 版本路由目标判定。
- 全局路由目标列表：新增 `GET /api/admin/v1/route-targets`（`AdminAuth`，普通 admin 可读；未登录 `401`）；query `alias_id?`/`channel_id?`（非法 UUID `400`）、`keyword?`（模型别名/渠道名/上游模型 ILIKE）、`page`/`page_size`（默认 20、最大 100，越界/非整数 `400`）；响应 `{items:[{id,alias_id,alias_name,version_id,version,is_active_version,channel_id,channel_name,channel_base_url,upstream_model,protocols,priority,weight,created_at,updated_at}],total,page,page_size}`（REQ-052 起不再含 `transform`/`capabilities`），排序 `priority ASC, weight DESC, id ASC`；既有 `/api/admin/v1/models/{alias_id}/targets` GET/POST/PATCH/DELETE 保持兼容与权限/审计/配置版本不变。
- 模型价格：`GET /api/admin/v1/models/prices` 新增 `alias_id` query 过滤（非法 UUID `400`，可与 `keyword`/分页组合）；`POST`/`PATCH` 币种白名单仅 `CNY`/`USD`，其他币种或空串返回 `400 invalid_currency`（`currency` 缺省为 `CNY`，DB 列默认亦为 `CNY`，响应/试算/快照币种处理不变）。
- 测试：`tests/req045_capabilities.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行；未设置跳过）覆盖 1..33 全新迁移、1..32 升级默认值/既有数据保留/触发器、0033 幂等、CHECK 拒绝矩阵（模态/max/币种）、非 CNY/USD 历史行迁移明确报错、模型能力创建默认/完整/保持顺序/重复 400/非法/PATCH 部分更新与显式 null 清空/合并校验/审计 payload、0033 种子仅高峰 2 条 ×2 与默认币种 CNY、门户 Key `created_by_role` 与成员创建 Key 分配 `403 key_assign_forbidden`、`is_listed` 与门户可见性（无路由隐藏/加路由可见/删光隐藏/disabled 隐藏/能力字段返回）、全局路由列表分页/排序/过滤/keyword/401/非法参数/嵌套兼容、价格 `alias_id` 过滤及币种白名单；既有 `req035_services.rs`/`req036_preview.rs`/`req039_binding.rs` 同步适配。

## 模型版本管理（REQ-042）

- 迁移 `0034_model_versions.sql`（`0001~0033` 未改动，可幂等重跑；全部新增表/列/变更列带中文 COMMENT）：
  - 新建 `model_versions`：`id uuid PK`、`alias_id uuid NOT NULL REFERENCES model_aliases(id)`、`version text NOT NULL`（CHECK `^[A-Za-z0-9._-]{1,32}$`）、`description text NOT NULL DEFAULT ''`、`status text NOT NULL DEFAULT 'inactive' CHECK (status IN ('active','inactive'))`、`activated_at timestamptz`、`created_by`/`updated_by uuid`、`created_at`/`updated_at timestamptz NOT NULL DEFAULT now()`；唯一索引 `model_versions_alias_version_key (alias_id, lower(version))`、部分唯一索引 `model_versions_single_active_key (alias_id) WHERE status='active'`（同时仅一版生效）、`model_versions_alias_idx`。
  - 回填：为每个既有 `model_aliases`（尚无版本）创建默认版本 `v1`（`active`，`activated_at=now()`）；`route_targets`/`model_prices` 新增 `version_id uuid REFERENCES model_versions(id)`，将既有路由/价格回填到对应别名 `v1` 后 `SET NOT NULL`，保留 `alias_id` 冗余列。
  - 唯一约束切换：删除旧 `route_targets_unique_key (alias_id,channel_id,lower(upstream_model))` 与 `model_prices_alias_id_key (alias_id)`；新建 `route_targets_version_unique_key (version_id,channel_id,lower(upstream_model))`、`route_targets_version_idx` 与 `model_prices_version_key (version_id)`。
  - 用量快照：`usage_requests`/`usage_request_items` 增 `model_version text NOT NULL DEFAULT ''`；`usage_requests` 增 `version_id uuid`（可空，无外键）。
  - 能力上限：`model_aliases.max_context_tokens`/`max_output_tokens` 列默认值设为 `1000000`/`128000`，并将既有 NULL 行回填为默认值（先上下文后输出且保证 output<=context；列保持可空以支持 PATCH 显式 null 清空）。
  - 思考模式（AC-004n）：`model_aliases` 新增 `thinking_enabled boolean NOT NULL DEFAULT true`、`reasoning_effort text NOT NULL DEFAULT 'high'` 与 CHECK `reasoning_effort IN ('low','medium','high','xhigh','max')`，既有行取默认开启 + high；列均带中文 COMMENT。（REQ-046 由迁移 0035 将 `reasoning_effort` 替换为多选 `reasoning_efforts`，详见下方 REQ-046 章节。）
  - `config_revisions` 表名白名单扩展为 12 张（新增 `model_versions`）并新增 `trg_model_versions_config_revision` 触发器；既有 `route_targets`/`model_prices` 等触发器保持。
- 模型别名 API（`/api/admin/v1/models[/{id}]`）：
  - 创建：`name = trim(name).to_lowercase()` 后校验 `^[a-z0-9][a-z0-9._/-]{0,63}$`（非法 `400 invalid_request`）；重复（大小写不敏感）`409 conflict`；同一事务自动创建默认版本 `v1`（active）；响应新增 `active_version_id`、`active_version`、`version_count`，`target_count` 改为 active 版本路由数、`is_listed` 改为 active 版本存在路由目标；接受 `thinking_enabled?`/`reasoning_efforts?`（缺省 `true`/全选 5 档，非法值 `400 invalid_request`，显式 `null` 取默认），响应/列表/详情/审计 payload 含 `thinking_enabled`/`reasoning_efforts`（REQ-046 起不再含 `reasoning_effort`）。
  - 更新：若传 `name` 且 `trim().to_lowercase()` 与当前名称不同 → `400 model_alias_name_immutable`（message「模型别名创建后不可修改，请重新创建」）；仅大小写相同视为无变更；其他字段部分更新照旧，`thinking_enabled`/`reasoning_efforts` 支持单独或同时更新（`reasoning_efforts` 提供非空子集整体替换，空数组/`null`/重复/未知值 `400 invalid_request`），审计 `changed_fields` 记录实际提交字段。列表/详情 join active 版本返回上述字段。
  - 删除：仍要求无路由目标且无价格行（否则 409）；允许删除时同事务清理该别名下的版本行。
- 版本 API（`AdminAuth`）：
  - `GET /api/admin/v1/models/{alias_id}/versions` → `{items:[{id,alias_id,version,description,status,activated_at,route_count,price_summary:{has_price,currency,item_count},created_at,updated_at}]}`；按 `created_at ASC, id ASC`；别名不存在 `404`。
  - `POST /api/admin/v1/models/{alias_id}/versions` body `{version, description?, copy_from_version_id?}`：版本格式 `^[A-Za-z0-9._-]{1,32}$`（非法 400），同别名 `lower(version)` 唯一（重复 409）；省略 `copy_from_version_id` 默认复制当前 active 版本的路由（含 `protocols/priority/weight`；REQ-052 起不再有 `transform`/`capabilities`）与价格（含 `currency/tier_scheme/schedule_id` 及明细 `model_price_items` 阶梯，生成独立新行）；显式 `null` 不复制；指定其他别名版本 `404`；有版本时新版本默认 `inactive`，零版本模型创建的首个版本自动 `active`（`activated_at=now()`，REQ-047）；审计 `model_version.create`（detail 含 `auto_activated`）；返回 201 版本摘要（含 `route_count`/`price_summary` 复制结果）。
  - `POST /api/admin/v1/models/{alias_id}/versions/{version_id}/activate`：事务内旧 active→inactive、目标→active（`activated_at=now()`），别名行锁串行化，部分唯一索引保证单活；重复激活幂等返回 200；目标不存在或不属于该别名 `404`；审计 `model_version.activate`。
  - `PATCH /api/admin/v1/models/{alias_id}/versions/{version_id}` body `{version?, description?}`：改名格式校验与唯一冲突 409；审计 `model_version.update`；版本删除见 REQ-047（`DELETE /api/admin/v1/models/{alias_id}/versions/{version_id}`）。
- 路由目标按版本：
  - 既有嵌套端点 `/api/admin/v1/models/{alias_id}/targets` 及同义 `/api/admin/v1/models/{alias_id}/route-targets`：GET 支持 `version_id?`（缺省 active；非法 UUID `400`；别名不存在/指定版本不属于别名/无 active `404`）；POST body 支持 `version_id?`（缺省 active；零版本模型未指定 `version_id` → `409 model_version_required`，指定版本不存在/不属于 alias → `404`，REQ-047）；PATCH/DELETE 按 target id 且校验 `alias_id` 匹配；响应 items 增 `version_id`/`version`；唯一冲突按 `(version_id, channel_id, lower(upstream_model))` 409。
  - 全局 `GET /api/admin/v1/route-targets`：items 增 `version_id`/`version`/`is_active_version`，新增可选 `version_id` 过滤（非法 UUID 400），默认全部版本；排序保持 `priority ASC, weight DESC, id ASC`。
- 价格按版本：
  - `GET /api/admin/v1/models/prices`（及 `/api/admin/v1/prices`）支持 `alias_id` + `version_id` 过滤（默认全部版本）；响应 `ModelPriceSummary` 增 `version_id`/`version`/`is_active_version`；`GET /api/admin/v1/models/prices/{id}` 同上。
  - `POST /api/admin/v1/models/prices` body 增 `version_id?`（缺省取 alias active 版本；零版本模型未指定 `version_id` → `409 model_version_required`，REQ-047；指定版本不存在/不属于 alias → `404`；alias 不存在 400）；同版本已有价格 `409 conflict`；价格表唯一键改为 `version_id`；`PATCH/DELETE` 按 price id（只影响该版本，历史版本价格保留可查）；`PATCH` body 兼容前端价格抽屉可选传 `version_id`：存在且与价格所属版本不同返回 `400 invalid_request`（不改库），省略照常更新（BUG-047 后端兼容）。
- 试算按版本：`POST /api/admin/v1/billing/preview` body 增 `version_id?`（缺省 alias active 版本）；按该版本价格表与路由默认协议（显式 `protocol` 仍优先）解析，usage 映射仍按 alias 覆盖 > 协议模板；响应增 `version_id`/`version`；版本不属于 alias/不存在/无 active 版本返回 `400 version_not_found`（alias 不存在仍 `400 alias_not_found`）。
- 门户可见性：`GET /api/portal/v1/models` 条件改为 `a.status='active' AND EXISTS (SELECT 1 FROM route_targets rt JOIN model_versions v ON v.id=rt.version_id WHERE v.alias_id=a.id AND v.status='active')`；无 active 版本或 active 版本无路由目标均不返回，能力字段、`thinking_enabled`/`reasoning_efforts`/`entry_protocols`（REQ-041）与 `owned_by` 保持不变。
- 思考模式请求映射（网关/翻译契约，AC-004n；REQ-046 更新为按所选集合回退）：请求传入 effort 按固定规则映射 `minimal→low`、`low→low`、`medium→high`、`high→high`、`xhigh→high`、`max→max`、`ultra→max` 得到目标档；请求未传 effort 时目标档默认 `high`；目标档不在模型配置的 `reasoning_efforts` 所选集合时，取所选集合中不高于目标档的最高档，若不存在则取所选集合最低档；`thinking_enabled=false` 时忽略推理（忽略/不下发思考参数）。
- 测试：新增 `tests/req042_versions.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行；未设置跳过）覆盖 1..34 全新迁移/幂等、1..33 升级回填 v1 与 `version_id`/旧索引删除/新索引/usage 版本列/能力上限回填与列默认值/思考模式列默认值与 CHECK/中文注释/`config_revisions` 触发器、DB 双 active 与版本大小写唯一/格式 CHECK 拒绝、别名小写规范化与不可修改 400、思考模式创建缺省/完整/非法 400/PATCH 部分更新/列表详情与门户字段、版本列表/默认复制/显式 null 不复制/重名 409/非法 400/单活激活幂等/审计/编辑、路由与价格按版本隔离（含 PATCH price 带匹配/不匹配/不带 `version_id`）及全局列表版本字段/过滤/排序、试算按版本价格与协议、门户按 active 版本路由可见性；同步更新 `tests/migrations_req035.rs`、`tests/req035_services.rs`、`tests/req036_preview.rs`、`tests/req039_binding.rs`、`tests/req040_protocols.rs`、`tests/req044_schedules.rs`、`tests/req045_capabilities.rs` 的版本字段/迁移版本断言/默认上限断言。

## 模型版本可删除与零版本模型（REQ-047）

- 删除版本 API：`DELETE /api/admin/v1/models/{alias_id}/versions/{version_id}`（`AdminAuth`）；成功返回 `204 No Content`；别名不存在、版本不存在或版本不属于该别名 `404`（不写审计、不改数据）。
  - 事务内顺序：`SELECT ... FROM model_aliases WHERE id=$1 FOR UPDATE`（别名行锁串行化）→ `lock_version` → 删除该版本 `model_price_items`/`model_prices`（先子表）→ 删除该版本 `route_targets` → 删除 `model_versions` 行。
  - 删除规则：删非生效版本直接删除，其他版本与当前生效版本不变；删生效版本且仍有剩余版本，自动将剩余版本中 `created_at` 最新（同时间按 `id DESC`）的一条设为 `active`（`activated_at=now()`、`updated_by=actor`），保持单活；删最后一个版本后模型进入零版本状态（`active_version_id=null`、`active_version=null`、`version_count=0`、`is_listed=false`、`target_count=0`，门户不可见，列表/详情/版本列表仍返回 `200`）。
  - 审计：`model_version.delete`（detail 含 `alias_id`/`version_id`/`version`/`was_active`/`deleted_route_count`/`deleted_price_count`/`auto_activated_version_id`，请求 `request_id`/客户端 IP 同现有风格）；若触发自动切换，同事务另写一条 `model_version.activate`（detail 含 `previous_active_version_id`、`auto_activated=true`、`trigger="model_version.delete"`）。
- 零版本兼容：`GET /api/admin/v1/models`、`GET /api/admin/v1/models/{id}`、`GET /api/portal/v1/models` 在零版本时均正常 `200`（SQL 以 `LEFT JOIN model_versions` 与 `COALESCE` 保证不 500；门户按 active 版本存在路由目标判定，故不返回）。`GET /api/admin/v1/models/{alias_id}/targets` 零版本且未指定版本仍 `404`（保持 REQ-042 语义）；`POST .../targets` 与 `POST /api/admin/v1/models/prices` 在零版本且未指定 `version_id` 时返回 `409 model_version_required`（message「该模型暂无版本，请先在版本管理中创建版本」），指定归属于该别名的有效 `version_id` 时照常创建。
- 零版本创建首个版本：`POST /api/admin/v1/models/{alias_id}/versions` 若该别名当前无任何版本，新版本自动 `active`（`activated_at=now()`），审计 `model_version.create` detail `auto_activated=true`；已有版本时新建版本保持默认 `inactive`（`auto_activated=false`）；零版本默认 `copy_from_version_id` 无 active 源（不复制路由/价格）。
- 无迁移：沿用 `0034_model_versions.sql` 外键与单活唯一索引，删除按子表→版本顺序在服务层事务内完成。
- 测试：新增 `tests/req047_version_delete.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行；未设置跳过）覆盖删除非生效版本（级联删路由/价格、其他版本不变、审计）、删除生效版本自动切换最新剩余版本（单活/审计）、删除最后一个版本后的零版本列表/详情/版本/门户与全局路由/价格查询、零版本创建首个版本自动生效与后续版本默认停用、零版本创建路由/价格 `409 model_version_required` 与指定有效 `version_id` 成功、不存在/跨模型 `404` 不写审计不改数据；同步更新 `tests/req042_versions.rs`（移除 `DELETE → 405` 断言，零版本创建价格改为 `409 model_version_required`）。

## 模型推理强度多选（REQ-046）

- 迁移 `0035_model_reasoning_efforts.sql`（`0001~0034` 未改动，可幂等重跑）：删除 `model_aliases.reasoning_effort`（旧单值列），新增 `reasoning_efforts text[] NOT NULL DEFAULT ARRAY['low','medium','high','xhigh','max']::text[]`（既有行由默认值自动回填全选 5 档）；CHECK `model_aliases_reasoning_efforts_check` 保证 `cardinality(reasoning_efforts) > 0`、无 NULL 元素且所有元素属于 `low/medium/high/xhigh/max`；PostgreSQL CHECK 不允许子查询，数组元素唯一性由应用层校验（重复返回 `400 invalid_request`），迁移内已注释说明；列带中文 COMMENT（默认全选、取值枚举、唯一性应用层校验、网关映射与回退规则）。
- 模型 API：`reasoning_efforts` 替代 `reasoning_effort`（`deny_unknown_fields` 拒绝旧字段）：
  - 创建 `POST /api/admin/v1/models`：缺省/显式 `null` → `["low","medium","high","xhigh","max"]`；显式子集原样保存并保持输入顺序；空数组、未知值、重复值、非数组均 `400 invalid_request`。
  - 更新 `PATCH /api/admin/v1/models/{id}`：提供 `reasoning_efforts` 整体替换（保持输入顺序），非法同上 `400 invalid_request`；空数组/显式 `null` 拒绝清空（显式 `null` 即使与 `description` 等其他字段同时提交也整体 `400 invalid_request`，不更新任何字段）；省略保持原值。
  - 响应/列表/详情/门户 `/api/portal/v1/models`/审计 payload 均返回 `reasoning_efforts: string[]`，不再含 `reasoning_effort`；`changed_fields` 记录 `reasoning_efforts`。
- 网关映射与回退（写入迁移 COMMENT 与 README）：请求 effort 映射 `minimal→low`、`low→low`、`medium→high`、`high→high`、`xhigh→high`、`max→max`、`ultra→max` 得目标档；未传 effort 目标档默认 `high`；目标档不在所选 `reasoning_efforts` 时取所选集合中 ≤ 目标档的最高档，否则取所选最低档；`thinking_enabled=false` 时忽略推理强度。
- 测试：`tests/req046_reasoning_efforts.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行；未设置跳过）覆盖 0035 fresh 1..35、upgrade 1..34→35（既有行回填全选/保留思考开关）、重跑×2 幂等、CHECK 拒绝空数组/未知值/NULL 元素、旧列已删、中文 COMMENT；API create 默认全选/显式子集/空数组/未知值/重复值/旧字段 400、PATCH 子集/清空拒绝、列表/详情/门户/审计字段一致。

## 标准协议用量映射与 video_output_tokens（REQ-048）

- 迁移 `0036_usage_mapping_standard_protocols.sql`（`0001~0035` 未改动，可幂等重跑）：`billing_items` 新增 `video_output_tokens`（name 视频输出、unit token、category output、description 多模态视频输出 token、status active，`ON CONFLICT (code) DO NOTHING`）；删除 `usage_mappings` 中 `alias_id IS NULL` 且 `protocol_code` 非 7 标准协议的厂商模板行；删除并重建 7 标准协议（`openai_chat/openai_responses/anthropic_messages/gemini_generate_content/bedrock_converse/openai_images/openai_audio`）协议模板行为内置完整矩阵；`alias_id IS NOT NULL` 的模型别名覆盖映射保留不动；重复执行结果一致。
- 协议清单与厂商回退（`modules/protocols.rs`）：路由/渠道/试算仍使用 20 项协议白名单；新增 `STANDARD_MAPPING_PROTOCOLS`（7 标准协议）与 `mapping_protocol_code(code)` 回退表：
  - `openai_chat` ← `deepseek_chat`/`moonshot_chat`/`dashscope_chat`/`ark_chat`/`zhipu_chat`/`minimax_chat`/`openrouter_chat`/`xai_chat`
  - `openai_responses` ← `openai_realtime`
  - `anthropic_messages` ← `moonshot_messages`/`minimax_messages`
  - `openai_images` ← `ark_images`
  - `gemini_generate_content` ← `ark_video`
  - 7 标准协议映射自身；未知协议返回 `None`（20 项白名单协议全部有回退目标）。
- 内置模板（`modules/usage_mappings/templates.rs`）：`builtin_templates()` 只返回 7 标准协议完整矩阵；`find_template(code)` 先经 `mapping_protocol_code` 解析标准协议；所有 config 含 `request={"constant":1}` 并通过 `config_is_valid`：
  - `openai_chat`：`text_input=prompt_tokens - cached - image - audio - cache_write_tokens`、`text_output=completion_tokens - reasoning - audio`、image/audio input tokens、cache_read、`cache_write_m`（`prompt_tokens_details.cache_write_tokens`）、`cache_write_h`（`prompt_tokens_details.cache_write_tokens_details.ttl_12h_tokens`，兼容位，官方当前缺失按 0）、reasoning_output、audio_output_tokens、web_search（`usage.server_tool_use.web_search_requests` 回退 `response.tool_usage.web_search.num_requests`，optional）。
  - `openai_responses`：`text_input=input_tokens - cached - cache_write_tokens + response.tool_usage.image_gen.input_tokens_details.text_tokens`、`text_output=output_tokens - reasoning + response.tool_usage.image_gen.output_tokens_details.text_tokens`、image_input_tokens/image_output_tokens（`response.tool_usage.image_gen.*_tokens_details.image_tokens`）、image_output_count（`response.output` where `type=image_generation_call` 计数）、cache_read、`cache_write_m`（`cache_write_tokens_details.ttl_30m_tokens` 回退 `cache_write_tokens`）、`cache_write_h`（`cache_write_tokens_details.ttl_12h_tokens`）、reasoning_output、web_search（`response.tool_usage.web_search.num_requests` 回退 `usage.server_tool_use.web_search_requests`，optional）。
  - `anthropic_messages`：`text_input=input_tokens`、`text_output=output_tokens - thinking_tokens`、reasoning_output、cache_read、`cache_write_m`（`cache_creation.ephemeral_5m_input_tokens` 回退 `cache_creation_input_tokens`）、`cache_write_h`、web_search。
  - `gemini_generate_content`：`text_input=promptTokenCount - cachedContentTokenCount - 非文本模态净输入`、`text_output=candidatesTokenCount - thoughtsTokenCount - 非文本模态输出`（无 details 数组时退化总量）、image/audio/video input & output tokens（含 `video_output_tokens`）、cache_read=`cachedContentTokenCount`、reasoning_output=`thoughtsTokenCount`、web_search（`response.candidates[0].groundingMetadata.webSearchQueries` 数组计数，optional）。
  - `bedrock_converse`：`text_input=inputTokens - cacheReadInputTokens - cacheWriteInputTokens`、`text_output=outputTokens`、cache_read、cache_write_m/h（`cacheDetails` ttl 5m/1h）、request。
  - `openai_images`：`text_input=input_tokens - input_tokens_details.image_tokens`（无 details 回退 `input_tokens`）、image_input_tokens、image_output_tokens（优先 `output_tokens_details.image_tokens`，无明细回退 `output_tokens`）、text_output（`output_tokens_details.text_tokens`，optional）、`image_output_count`（`response.data` 数组计数）、request。
  - `openai_audio`：`text_input` 优先 `input_token_details.text_tokens`，否则 `input_tokens - audio_tokens`（全部 source 与顶层 optional）、audio_input_tokens、audio_input_seconds=`usage.seconds`、text_output 优先 `output_token_details.text_tokens`，否则 `output_tokens - output_token_details.audio_tokens`（optional/clamp_min 0，避免与 audio_output_tokens 重复计费；duration 无 token 字段时=0 且不记 `mapping_miss`）、audio_output_tokens、request。
- optional 语义（`crates/mf-billing/src/mapping.rs` + `backend` 校验同步）：source 或顶层 config 允许 `optional: bool`（非 bool 拒绝）；optional 来源/表达式路径缺失按 0 计且不记 `mapping_miss`，非 optional 主正项缺失仍记 `mapping_miss`。7 标准协议模板中主正项保持 required，减项与细节项标 optional，使 plain usage `{"prompt_tokens":1000,"completion_tokens":500}` 试算 openai_chat 无 `mapping_miss`、`cache_read=0`。
- 服务/API：`POST/PATCH /usage-mappings` 协议模板（`protocol_code`）只接受 7 标准协议，厂商协议返回 `400 invalid_request`；`alias_id` 覆盖映射不变；list 过滤仍允许 20 项白名单协议（迁移后仅 7 标准协议有模板行）；`apply-template` 将厂商协议按回退表解析为标准模板应用，返回解析后的标准 `protocol_code`（协议模板作用域统一写入标准协议；alias 覆盖写入 alias）。
- 内部/兼容 API（REQ-048/AC-010）：管理端「模型管理」页的「用量映射」Tab 及前端别名覆盖编辑入口已移除，日常唯一维护入口为 `/billing-items` 计费项页面的「映射」抽屉（维护 7 标准协议模板，对同协议下全部模型公用）；后端保留的 `/api/admin/v1/usage-mappings` 系列接口（`GET/POST/PATCH/DELETE`、`GET /templates`、`POST /apply-template`，含协议模板与 `alias_id` 模型别名覆盖）属于**内部/兼容能力**，仅用于兼容既有调用与内部维护，不再作为前端主流程暴露；其中协议模板仍严格只接受 7 标准协议。
- 试算：`modules/billing/service.rs` 读取 `usage_mappings` 前按 `mapping_protocol_code` 将请求/路由协议回退为标准协议（响应 `protocol` 仍为原始请求协议），保证网关路由使用厂商协议时复用标准模板。
- 测试：`tests/req048_standard_protocols.rs` 覆盖 7 标准协议矩阵求值（含 Gemini 有/无 details、OpenAI Images/Audio、optional 语义）、迁移 0036 fresh 1..36 / upgrade 1..35→36（12 vendor 行 + alias 覆盖场景）/重跑×2 幂等、`video_output_tokens` 字段、隔离库 `deepseek-flash` openai_chat plain usage 试算无 `mapping_miss`（text_input=1000、text_output=500、cache_read=0、金额正确）及 vendor 协议回退与 upsert 400/200；`crates/mf-billing/tests/engine.rs` 覆盖 optional 来源/顶层/数组与主正项缺失语义。

## 预置计费项映射完整化（REQ-055）

- 迁移 `0040_preset_mapping_completeness.sql`（`0001~0039` 未改动，幂等 upsert，仅协议模板行 `alias_id IS NULL`）：按上节 REQ-048 矩阵补齐官方字段（openai_chat/responses/gemini_generate_content/openai_images/openai_audio），其它协议行与 `alias_id` 非空的模型别名覆盖映射保持不动；重复执行结果一致。
- 同步 `backend/src/modules/usage_mappings/templates.rs` 内置模板与 DB 完全一致：`openai_chat` 10→11 项（+`web_search`）、`openai_responses` 8→11 项（+`image_input_tokens`/`image_output_tokens`/`image_output_count`）、`openai_images` 5→6 项（+`text_output`）、`gemini_generate_content` +`web_search`（11→12 项）、`openai_audio` 项不变但 `text_input`/`text_output` 配置改为全 optional 并优先 `text_tokens`、回退总量扣 audio token。
- 不可映射项（官方 7 标准协议 usage 无对应字段，属 Seedream/Wan 等厂商扩展）：`image_input_count`、`video_input_seconds`、`video_output_seconds` 保持无模板映射；管理端映射抽屉中，协议内置模板不含当前计费项且无映射行时状态显示「不适用」（Tooltip「官方标准协议 usage 无对应字段，可按需新增自定义映射」），模板含该项但无映射行显示「未映射」，两者映射配置列均为 `—` 且仍保留「新增映射」自定义入口；其余协议无模态明细的单元格同样标注「不适用」。
- 测试：`tests/req055_mapping_completeness.rs` 覆盖 Responses image_gen/web_search/output 计数、Chat/Gemini web_search optional 回退、Images output 明细/回退与 text_output、Audio tokens/duration 无 `mapping_miss`；迁移 0040 fresh 1..40 / upgrade 1..39→40 / 0040 原文重跑×2 幂等 / DB 与 `builtin_templates()` 完全一致 / 其它行与 alias 覆盖保留；各迁移版本断言同步为 40（REQ-041 起随迁移 0041 顺延为 41）。

## 门户模型广场扩展（REQ-049）

- 门户模型接口 `GET /api/portal/v1/models`：每项新增 `provider_id`（UUID）、`provider_name`（供应商名）与 `protocols`（string[]，取模型 `entry_protocols` 对外入口协议，默认三协议，按 `modules/protocols.rs` 的 `PROTOCOL_CODES` 白名单顺序稳定输出；不随 active 版本路由目标 `protocols` 变化；无路由/无 active 版本模型不在门户列表中）。既有字段（`id`/`name`/`owned_by`/`description`/能力/`thinking_enabled`/`reasoning_efforts`/`entry_protocols`（REQ-041））与门户鉴权（`PortalAuth`，未认证 `401`）保持。
- 供应商筛选：`GET /api/portal/v1/models?provider_id=<uuid>`；handler 通过 `PortalModelListQuery` 解析可选 `provider_id: Option<Uuid>`，非法 UUID 映射为 `400 invalid_request`；SQL 条件 `a.provider_id = $1`，仅返回该供应商已上架模型；不存在的 `provider_id` 返回 `200 { "items": [] }`。
- 测试：`tests/req049_portal_models.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖 provider 字段、`protocols` 取模型 `entry_protocols`（默认三协议/白名单顺序/不随 active 版本路由协议变化/PATCH 收窄后输出子集）、供应商改名同步、`provider_id` 过滤命中/空/非法 UUID 400、未登录 401 与 owner/member 可访问。

## 内部网关快照与节点心跳（REQ-037）

- 迁移 `0037_gateway_config_revisions.sql`（`0001~0036` 未改动，可幂等重跑）：`config_revisions.table_name` 白名单由 12 表扩展为 16 表，新增 `virtual_keys`（Key 创建/审批/启停/限额/白名单/分配等）、`tenants`（状态/分组）、`users`（状态）、`holiday_calendar`（节假日变更）四张表；`mf_bump_config_revision()` 改为从 `to_jsonb(NEW/OLD)` 取 `id`（无 `id` 主键的 `holiday_calendar` 取 `date`）生成 `row_id`/`summary`/`detail`，既有 12 张配置表的摘要行为保持不变；为四张新表新增 `trg_*_config_revision` AFTER INSERT/UPDATE/DELETE 触发器（`DROP TRIGGER IF EXISTS` + `CREATE`，重跑幂等）；更新 `config_revisions` 表/列/函数中文 COMMENT（16 张配置表、白名单列表、detail 不复制 secret/ciphertext/hash）。`system_settings` 不触发 config_revision（沿用 REQ-035 既有约定「settings must not bump config_revisions」），其 fx 相关变更由 REQ-038 追加 `fx_rates` 后经 `fx_revision` 刷新；`fx_rates` 本身使用独立 `fx_revision`，不写 config_revisions。`modules/config_revisions/dto.rs` 的 `CONFIG_TABLE_NAMES` 同步为 16 项。
- 鉴权（`api/routes/gateway/auth.rs`）：`GET /internal/gateway/v1/snapshot` 与 `POST /internal/gateway/v1/nodes/heartbeat` 均要求请求头 `X-Gateway-Token` 严格等于 env `GATEWAY_INTERNAL_TOKEN`（进程启动时 `AppState::new` 读取，trim 后空白视为未配置；常量时间比较）；未配置 token → `503 gateway_internal_unavailable`（不暴露配置细节）；缺少/空 token 头 → `401 unauthorized`；值不匹配或非 ASCII → `403 forbidden`；不要求 admin JWT。测试/定制可通过 `AppState::with_gateway_internal_token(Option<String>)` 覆盖。
- 快照 `GET /internal/gateway/v1/snapshot`（`modules/gateway/{dto,repository,service}.rs`）：返回 `schema_version: 1` 的编译快照 JSON，含 `config_revision`（`config_revisions` 最大 id 或 0）、`fx_revision`（REQ-038：读取 `fx_state.revision`，无行时 0）、`snapshot_hash` 及以下主体：
  - `aliases`：仅 `model_aliases.status='active'` 且存在 `status='active'` 的 `model_versions` 且有路由目标的模型，按 `name` 升序；字段含 `alias_id/name/owned_by/description/status/provider_id/provider_code/provider_name/active_version_id/active_version/thinking_enabled/reasoning_efforts/reasoning_effort`（旧字段兼容：含 `high` 取 `high`，否则取所选最高档）、`entry_protocols`（REQ-041：模型对外入口协议集合，默认 `["openai_chat","openai_responses","anthropic_messages"]`）、能力字段（输入/输出模态、结构化输出、工具、最大上下文/输出 tokens）、`currency/tier_scheme/schedule/items/routes/mappings_by_protocol`。`schedule` 由 `model_prices.schedule_id` 关联 `billing_schedules` 解析为 `{timezone, rules}`（`holiday_calendar` 非空时才带该键，保证 `mf-billing::compile_schedule` 可编译）；`items` 取自 `model_price_items`（`channel_id IS NULL`，含 `item_code/unit/category/per_units/prices/cost_prices/cost_mode/cost_mapping/status/mapping`，`mapping` 为默认首个路由协议解析后的 `CompiledExpr` AST）；无价格表的已上架模型仍进入快照，回退 `currency="CNY"`、`tier_scheme={"levels":[]}`、`schedule={}`、`items=[]`。`routes` 仅含 active 版本路由，按 `priority ASC, created_at ASC, id ASC`，字段 `route_target_id/version_id/channel_id/upstream_model/protocols/priority/weight/transform/capabilities`。
  - `mappings_by_protocol`：值为**原始合并配置 JSON**（`alias` active 覆盖 > 7 标准协议 active 模板，供网关直接传给 `mf_billing::compile_price_book`）；键包含 7 个标准协议（`openai_chat/openai_responses/anthropic_messages/gemini_generate_content/bedrock_converse/openai_images/openai_audio`）及该别名路由声明的所有协议，厂商协议按 `modules/protocols.rs::mapping_protocol_code` 回退到对应标准模板后合并；无任何映射的协议输出 `{}`；构建时用 `mf_billing::compile_mapping` 校验每个协议映射并用 `compile_price_book` 校验完整价格表（默认路由协议），非法配置返回 500（不返回半成品）。
  - `providers`（`id/code/name/status`）、`channels`（`id/name/base_url/protocol_base_urls/weight/status/auth_type/auth_header_name/auth_value_prefix/extra_headers`；`extra_headers` 为 `[{name,value}]`，认证配置来自 `channels` 表供上游转发拼头）、`channel_keys`（`id/channel_id/label/secret_ciphertext/secret_last4/status/weight/expires_at`，仅密文与末 4 位，不含明文）。
  - `virtual_keys`：`id/tenant_id/created_by/assigned_user_id/name/key_hash/key_prefix/prefix/status/approval_status/allowed_models/rpm_limit/tpm_limit/expires_at`；`key_hash` 为库内 32 字节 SHA-256 的小写 hex，`key_prefix` 与 `prefix` 同值（兼容不同消费方字段名），不含明文；`expires_at` 恒为 `null`（当前 `virtual_keys` 表无此列，待后续需求新增列后填充）。
  - `tenants`（`id/status/group_id`）、`users`（`id/tenant_id/status`，供网关校验创建者/分配用户状态）、`billing_items`（`id/code/name/unit/category/description/status`）、`fx`（按 `base_currency` 取 `quote_currency='CNY'` 最新行，字段 `base_currency/quote_currency/market_rate/effective_rate` 为 `numeric(20,10)` 原样字符串、`markup_bp/rate_id/source/fetched_at`，无汇率行时 `{}`）、`holidays`（`{"calendar": ["YYYY-MM-DD", ...]}`，来自 `holiday_calendar.date` 升序；当前表无日历名分组列，统一置于 `calendar`）、`groups`（`{group_id: multiplier_bp}`，含全部行）、`settings`（fx 相关 5 键：`fx_markup/fx_provider_url/fx_refresh_seconds/fx_stale_seconds/fx_manual_rates`，未落库键回退 `modules/settings/dto.rs` 默认值）。
  - `snapshot_hash`：将不含 `snapshot_hash` 的主体转换为 `serde_json::Value`（对象键排序）后紧凑序列化取 SHA-256 小写 hex，再将 `snapshot_hash` 插入响应对象；消费方删除 `snapshot_hash` 后 `serde_json::to_vec` 即可复算。相同配置连续请求返回完全一致的 JSON 与 hash。
- 条件请求（304）：`GET /internal/gateway/v1/snapshot?since_revision=<n>` 仅比较 `config_revision`；推荐传 `since_revision=<config_revision>&since_fx_revision=<fx_revision>`，或 `since_revision=<config_revision>:<fx_revision>`，两者同时相等才返回 `304 Not Modified`（空 body）；参数非整数/负数/复合格式非法返回 `400 invalid_request`。当前 `config_revision`/`fx_revision` 查询与快照构建分步读取，构建期间发生的新变更由下一次 revision 变化自愈。
- 节点心跳 `POST /internal/gateway/v1/nodes/heartbeat`：同 token 鉴权；请求体 `{node_id, config_revision, fx_revision, started_at}`（`started_at` 任意 JSON，`config_revision`/`fx_revision` 缺省 0 且不可为负；`node_id` trim 后 1~128 字符且不含控制字符）；记录到 `AppState.gateway_nodes` 内存 map（按 `node_id` 覆盖最新值，含 `received_at`），返回 `200 {"status":"ok","node_id", "config_revision", "fx_revision", "received_at"}`；非法请求体 `400 invalid_request`。心跳不写库、不阻塞主流程。
- 测试：`tests/req037_gateway_snapshot.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖 0037 fresh 1..37 / upgrade 1..36→37（既有 12 表触发器与数据）+重跑×2 幂等、白名单拒绝未知表、四张新表 insert/update/delete 触发 config_revisions 及 detail 无敏感信息、中文 COMMENT；快照鉴权矩阵（未配置 503/无 401/错 403/对 200）、内容完整性（上架过滤、价格/档位/时段/映射合并/vendor 回退、channels/providers/channel_keys 密文无明文、virtual_keys hex 与字段、tenants/users/billing_items/fx/holidays/groups/settings、无明文泄漏）、snapshot_hash 复算与稳定、since_revision/组合 cursor 304、配置与汇率变化递增/刷新、心跳 200/覆盖/400 与鉴权。既有集成测试中硬编码的 `latest_version == 36`/`1..=36` 断言已同步更新为 37。

## 路由目标移除 transform/capabilities 与多渠道路由（REQ-052）

- 迁移 `0039_route_targets_drop_transform_capabilities.sql`（`0001~0038` 未改动，可幂等重跑）：`ALTER TABLE public.route_targets DROP COLUMN IF EXISTS transform; DROP COLUMN IF EXISTS capabilities;` 并更新 `route_targets` 表中文 COMMENT；`config_revisions` 触发器 `mf_bump_config_revision()` 通过 `to_jsonb(NEW/OLD)->'id'` 取行标识，不依赖被删列，增删改仍正常写入 `config_revisions`。
- 后端路由目标模块（`modules/route_targets/{dto,repository,service,validation}.rs`）：`Create/UpdateRouteTargetRequest` 删除 `transform`/`capabilities`（`deny_unknown_fields` 下旧字段请求返回 `400 invalid_request`）；`RouteTargetSummary`/`RouteTargetGlobalItem`/`NewRouteTarget`/`RouteTargetUpdate`、SELECT/INSERT/UPDATE、服务层默认/校验/审计 payload/`changed_fields` 同步移除；`validation.rs` 删除 `transform_is_valid`/`normalize_capabilities` 及对应单测；`GET /models/{alias_id}/targets` 与 `GET /api/admin/v1/route-targets` 响应不再返回两字段。
- 网关快照（`modules/gateway/{dto,repository,service}.rs`）：`SnapshotAliasRoute`/`RouteRow` 与快照 SQL 移除 `transform`/`capabilities`，快照 JSON `aliases[].routes[]` 仅含 `route_target_id/version_id/channel_id/upstream_model/protocols/priority/weight`。
- 版本复制：`model_versions::repository::copy_route_targets` 只复制 `protocols/priority/weight` 等现存列。
- 多渠道路由（保持并补测试）：同一模型版本可创建多条路由目标（`(version_id, channel_id, lower(upstream_model))` 唯一，允许不同渠道/优先级/权重）；按 `priority ASC` 升序、同优先级按 `weight` 加权，失败自动 fallback 下一条。
- 测试：新增 `tests/req052_route_targets.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖 1..39 fresh ×2 幂等与 `latest_version=39`、1..38→39 upgrade、0039 原文重跑×2 幂等、`transform`/`capabilities` 列已不存在、表注释、`config_revisions` 触发器 insert/update/delete 仍按 `id` 记录、同版本多条不同渠道路由目标创建/列表/PATCH/DELETE、旧字段 POST/PATCH 400、响应/全局列表/审计 detail 与 `changed_fields` 均不含两字段；同步迁移版本断言 38→39（`migrations_req035`/`req037_gateway_snapshot`/`req039_binding`/`req040_protocols`/`req042_versions`/`req044_schedules`/`req045_capabilities`/`req046_reasoning_efforts`/`req048_standard_protocols`/`req051_openai_cache_write_mappings`）并清理测试夹具中的旧字段。

## 多协议入口配置与用量协议快照（REQ-041）

- 迁移 `0041_multi_protocol_entry.sql`（`0001~0040` 未改动，可幂等重跑；全部新增列带中文 COMMENT）：
  - `model_aliases` 新增 `entry_protocols text[] NOT NULL DEFAULT ARRAY['openai_chat','openai_responses','anthropic_messages']::text[]`，CHECK `model_aliases_entry_protocols_check` 要求非空、无 NULL 元素且为三入口协议白名单子集；既有模型别名自动获得默认三协议。
  - `usage_requests` 与 `usage_request_items` 各新增 `entry_protocol text NOT NULL DEFAULT ''`（客户端入口协议快照）与 `protocol text NOT NULL DEFAULT ''`（实际上游协议快照）；`usage_requests` 新增索引 `usage_requests_protocol_created_idx (protocol, created_at DESC)` 与 `usage_requests_entry_protocol_created_idx (entry_protocol, created_at DESC)`。
  - `config_revisions` 触发器沿用 0014 已建的 `trg_model_aliases_config_revision`，更新 `entry_protocols` 仍按行 id 写入配置版本。
- 模型别名 API：`POST /api/admin/v1/models` 与 `PATCH /api/admin/v1/models/{id}` 接受 `entry_protocols`（`openai_chat`/`openai_responses`/`anthropic_messages`/`gemini_generate_content`）；create 缺省/显式 `null` 取默认四协议（`openai_chat`/`openai_responses`/`anthropic_messages`/`gemini_generate_content`），显式子集保持输入顺序；PATCH 支持收窄（省略保持原值），空数组、未知协议、重复值或显式 `null` 一律 `400 invalid_request` 且不更新任何字段；列表/详情/门户模型响应（`GET /api/portal/v1/models`）均返回 `entry_protocols`；创建/更新审计 detail 与 `changed_fields` 记录 `entry_protocols`。
- 迁移 `0054_gemini_entry_protocol.sql`（`0001~0053` 未改动，幂等）：重建 `model_aliases_entry_protocols_check`，入口协议白名单新增 `gemini_generate_content`（仍禁止空数组/NULL 元素/其它协议）；同步中文 COMMENT。
- 迁移 `0055_gemini_entry_protocol_backfill.sql`（`0001~0054` 未改动，幂等）：既有 `model_aliases.entry_protocols` 缺失 `gemini_generate_content` 的行按原顺序追加该协议（已有则跳过），列默认值更新为四协议全开并同步中文 COMMENT。
- 网关快照（`modules/gateway/{dto,repository,service}.rs`）：`aliases[]` 新增 `entry_protocols`（`Vec<String>`，默认三协议，供网关校验入口协议并推导 passthrough/translation）。
- 测试：`tests/req041_multi_protocol_entry.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖目录版本连续 1..41、upgrade 1..40→41 既有别名/用量行默认值与数据保留、0041 重跑×2 幂等、CHECK 拒绝矩阵、列类型/默认值/索引/中文 COMMENT、config_revisions 触发器；API 覆盖创建默认/显式子集保序/非法 400、PATCH 收窄/非法与显式 null 400 且不更新、详情/列表/门户 `entry_protocols`、审计 payload 与 `changed_fields`；`tests/req037_gateway_snapshot.rs` 断言 `aliases[].entry_protocols` 默认三协议；各既有迁移版本断言同步为 41。

## 虚拟 Key 明文加密查看与门户分时规则（REQ-057）

- 迁移 `0042_virtual_key_ciphertext.sql`（`0001~0041` 未改动，可幂等重跑）：`virtual_keys` 新增可空 `key_ciphertext text` 与中文 COMMENT（AES-256-GCM 密文，仅新 Key 写入；迁移前既有 Key 为空且不可恢复，需重新创建 Key）。
- 加密存储：`modules/channels/crypto.rs` 新增 `virtual_key_key_from_config(config)`，由 `SHA-256("model-ferry:virtual-key-secret:v1:" || JWT_SECRET)` 域分离派生 32 字节密钥（不复用 `CHANNEL_SECRET_KEY`）；`AppState.virtual_key_key` 注入 `VirtualKeysService`；`POST /api/portal/v1/keys` 创建时将完整明文 `encrypt_secret` 为 `v1:` 前缀 AES-256-GCM 密文与 `key_hash`/`key_prefix` 同事务写入 `key_ciphertext`，创建响应仍仅返回一次明文，明文/密文不落日志、审计与列表。
- 查看接口：`GET /api/portal/v1/keys/{id}/secret`（`PortalAuth`）成功返回 `{id, key}` 并带 `Cache-Control: no-store`；按租户查 Key 并复用 `visible_to`（owner/创建者/被分配者），不可见或跨租户/不存在均 `404`；`key_ciphertext` 为空（旧 Key）返回 `409 key_secret_unavailable`；解密失败返回 `500 internal_error`；成功写审计 `virtual_key_secret_revealed`，detail 仅含 `tenant_id`/`key_id`/`name`/`key_prefix`，不含明文/密文。
- 列表/详情摘要：`KeySummary` 新增 `secret_available: bool`（`k.key_ciphertext IS NOT NULL`），不返回明文/密文；旧 Key 为 `false`。
- 门户模型分时规则：`PortalModelPricing` 新增 `schedule: {name, description, timezone, rules} | null`；`load_portal_model_pricing` 通过 `model_prices.schedule_id` LEFT JOIN `billing_schedules` 返回规则；未关联或无行返回 `null`；不返回 `id`/`holiday_calendar`/成本等内部字段。
- 测试：`tests/req057_virtual_key_secret.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖目录版本 1..42、fresh 1..42 ×2 幂等、upgrade 1..41→42、0042 原文重跑×2 幂等、列类型/可空/中文 COMMENT、创建后查看返回原 Key 与 `Cache-Control: no-store`、旧 Key `409 key_secret_unavailable`、未分配 member/跨租户/不存在 `404`、列表/详情无明文/密文且 `secret_available` 正确、审计 detail 无明文/密文；`tests/req056_portal_pricing.rs` 覆盖 deepseek-flash 返回 DeepSeek 分时规则（name/description/timezone/两条 peak ×2 rules）且 gpt-6-2-sol `schedule=null`；各既有迁移版本断言同步为 42。

## `mf-worker` 计费落库、FX 与对账（REQ-038）

- 迁移 `0043_fx_state.sql`（`0001~0042` 未改动，可幂等重跑）：新增单行表 `fx_state(id integer PRIMARY KEY DEFAULT 1 CHECK (id = 1), revision bigint NOT NULL DEFAULT 0, updated_at timestamptz NOT NULL DEFAULT now())` + 初始行 `(1, 0)` + 中文 COMMENT；`fx_state.revision` 为 `fx_revision` 权威值，`modules/gateway/repository.rs::fx_revision` 改读之（无行时 0），网关快照/计费事件 `fx_revision` 与条件请求 `since_fx_revision` 随之递增。
- 入口 `src/bin/mf-worker.rs`（`cargo build -p mf-admin --bin mf-worker` / `cargo run -p mf-admin --bin mf-worker`），实现在 `src/worker/{config,consumer,event,persist,fx,reconcile,spool,runtime,redis_util}.rs`。env：必填 `DATABASE_URL`、`REDIS_URL`；可选 `WORKER_GROUP`（默认 `mf-worker`）、`WORKER_CONSUMER_NAME`（默认 `<hostname>-<pid>`）、`WORKER_BATCH_SIZE`（50）、`WORKER_BLOCK_MS`（2000）、`WORKER_RETRY_MAX`（5）、`WORKER_RECONCILE_SECONDS`（60）、`WORKER_FX_CHECK_SECONDS`（30）、`FX_HTTP_TIMEOUT_SECONDS`（10）、`GATEWAY_SPOOL_DIR`（可选 spool 补投目录）、`WORKER_CLAIM_IDLE_MS`（pending 重试空闲阈值，默认 60000）、`WORKER_CONCURRENCY`（批次内并发落库数，默认 4，1..=64）、`WORKER_DLQ_REPLAY_ENABLED`（默认 true）、`WORKER_DLQ_REPLAY_INTERVAL_SECONDS`（30）、`WORKER_DLQ_REPLAY_BATCH`（50）、`WORKER_DLQ_REPLAY_MAX_ATTEMPTS`（5）。收到 SIGINT/SIGTERM 后完成当前批次再退出。
- Stream 消费：worker 的 Redis 异步连接统一经 `worker/redis_util.rs::connect` 配置 `AsyncConnectionConfig::set_response_timeout(None)`（覆盖 `XREADGROUP ... BLOCK <ms>` 默认 2000ms、`BLOCK 0` 无限阻塞及 `XPENDING` 等，避免 redis 1.8.5 默认 500ms 响应超时，BUG-085），`XREADGROUP` 失败时退避并重建连接/确保 consumer group；启动 `XGROUP CREATE mf-usage:stream <group> $ MKSTREAM`（BUSYGROUP 忽略）；`XREADGROUP GROUP <group> <consumer> COUNT <n> BLOCK <ms> STREAMS mf-usage:stream >`；批次内按 `WORKER_CONCURRENCY` 并发事务落库；成功/重复/进 DLQ 后 `XACK` 并尽力 `XDEL` 已 ACK 的 stream 条目（限制无限增长且保留 pending）；落库失败保留 pending，`XPENDING IDLE ...` + `XCLAIM` 空闲超阈值重试；投递次数达到 `WORKER_RETRY_MAX` 或非法事件（非法 JSON、不支持 `schema_version`、request_id 不一致等）进入 `mf-usage:dlq`。DLQ 消息标记 `error_kind` 与 `replayable`：非法事件 `replayable=0` 不重投；持久化失败的 `retry_exhausted` 可重投，worker 周期执行 `replay_dlq_once` 将 `replayable=1` 且 `replay_count < WORKER_DLQ_REPLAY_MAX_ATTEMPTS` 的消息通过 Lua 原子 `XADD mf-usage:stream + XDEL dlq` 回注，消费侧按 request_id 幂等去重；配置 `GATEWAY_SPOOL_DIR` 时扫描 `*.json` 补投 `mf-usage:stream`，成功后移入 `done/`（失败/非法保留）。
- 幂等落库（单 PG 事务/事件）：`usage_requests INSERT ... ON CONFLICT (request_id) DO NOTHING RETURNING id`，未插入即重复事件直接 ACK；写入请求全字段（token 从 `usage`/`raw_usage` 提取，兼容 OpenAI `prompt_tokens`/`completion_tokens`、Anthropic `input_tokens`/`output_tokens` 与 Gemini `usageMetadata`（`promptTokenCount`、`candidatesTokenCount + thoughtsTokenCount`、`cachedContentTokenCount`、`thoughtsTokenCount`、`totalTokenCount`）；扣费/成本取 `charge.charge_cny_micro`/`cost_cny_micro`，请求级 FX 取 `charge.fx`，`price_snapshot=charge`，`created_at` 取 `requested_at` 或当前时间；缺失列不伪造）；`usage_attempts` 取 `perf.attempts[]`（`ON CONFLICT (request_id, attempt_index) DO NOTHING`；事件成功时成功尝试行回填事件级 token/扣费/成本/`raw_usage`，其余失败尝试为 0）；`usage_request_items` 取 `charge.lines[]` 写全字段（含行级 FX/换汇成本/上下文/上游错误/性能快照、`entry_protocol/protocol/model_version` 取事件；`alias_name/provider_code/channel_name/trace_id` 缺失告警并用空串；行级上下文优先取 `line.context`，否则回退事件级字段）。
- 账本/钱包：`strict` 且 `R = reserve_amount_micro > 0` → `reserve`（amount 0, frozen_delta +R, 幂等键 `usage:{id}:reserve`）→ success `commit`（amount `-A`, frozen_delta `-R`, `usage:{id}:commit`），否则 `refund`（0, `-R`, `usage:{id}:refund`）；`soft` 或 `R=0` → success 且 `A>0` 仅 `commit`（`-A`, 0），非成功无账本。钱包 `SELECT ... FOR UPDATE` 顺序累加并 `version+1`；`quota_ledger` 写 `amount/balance_after/frozen_delta/frozen_after/ref_id/operator_type='system'/operator_id='mf-worker'/note`；幂等键冲突跳过、不重复改钱包；`frozen < 0` 返回错误重试，余额超出信用额度记 `overdraft` 告警。
- FX（每 `WORKER_FX_CHECK_SECONDS`）：读取 `system_settings` 的 `fx_provider_url/fx_refresh_seconds/fx_stale_seconds/fx_markup/fx_manual_rates`（默认与设置白名单一致：URL `https://open.er-api.com/v6/latest/USD`、refresh 600s、stale 3600s、markup `default_bp=200`、manual `{}`）。到期且 URL 非空 → HTTP GET（reqwest rustls，超时 `FX_HTTP_TIMEOUT_SECONDS`），校验 `result`（若存在）为 `success`、`base_code`/`base` 为 `USD`、`rates.CNY` 存在；推导 `X→CNY = rates.CNY / rates.X`，`fx_manual_rates` 覆盖 `market` 且 `source='manual'`，`bp = by_currency[X] ?? default_bp`，`effective = market × (1 + bp/10000)`（`mf_billing::{Rate,FxRate}` 定点计算）；事务写 `fx_rates`（append-only，跳过 CNY）→ `fx_state.revision += 1` → 更新 Redis hash `mf-fx:current`（field=币种，value JSON `{market_rate,markup_bp,effective_rate,rate_id,source,fetched_at}`）并 `PUBLISH mf-cfg:rev`。`fx_markup`/`fx_manual_rates` 变化时用最新非手动 `market_rate`（手动覆盖用新手动值）重算并追加（source=`settings-recalc` 或 `manual`）、revision+1、更新 Redis/通知；首次启动按值比对补齐（含无 URL 仅手动汇率）；抓取失败保留旧值告警；最新 provider `fetched_at` 超过 `fx_stale_seconds` 按 `stale_seconds` 节流告警；无 URL 且无手动为空态不写。
- 对账（每 `WORKER_RECONCILE_SECONDS`）：分页遍历 `wallets`，以 PG 为准比较/修复 Redis `mf-bal:{tenant}`（`balance + credit_limit - frozen`）与 `mf-frozen:{tenant}`（修复写回时保留原 TTL，缺失/无过期回退 gateway 热键默认 TTL 300s，可用 `GATEWAY_HOT_KEY_TTL_SECONDS` 覆盖；并 `DEL mf-gen:{tenant}` 轮换代际——下次 gateway Lua INCR `mf-gen-seq` 生成新代，在途 strict 回执按 generation mismatch 结算，避免旧回执虚高余额）；检查 `balance == Σ quota_ledger.amount`、`frozen == Σ quota_ledger.frozen_delta`（不一致告警，不自动改账）；`SCAN mf-rsv:*` 回收 `expires_at` 已过或 TTL 缺失（`TTL < 0`）的孤儿预留：事务写 `refund` 账本（幂等键 `usage:{request_id}:refund`、amount 0、frozen_delta `-R`（wallet frozen 不足时按实际冻结钳制并告警）、note `orphan reservation`、operator `system/mf-worker`）+ `wallets.frozen` 减少 + `version+1`，幂等键冲突跳过；删除 rsv 并按 PG 修复 Redis（同上保留 TTL 并轮换 `mf-gen`）；未过期 rsv 保留不跳过修复（旧回执 generation mismatch 结算，未到达由过期孤儿回收兜底），`mf-gen-seq` 不改；最近 24h `usage_requests.cost_micro/upstream_cost_micro` 与 `Σ usage_request_items.amount_cny_micro/cost_amount_cny_micro` 不一致告警；每轮输出计数日志。
- 测试：`tests/worker_billing.rs`（strict 成功/失败/取消、soft 成功/失败、usage/attempts/items/ledger/wallet 全字段与不变量、重复事件/重放幂等）、`tests/worker_consumer.rs`（consumer group、ACK、多 consumer 重复幂等、非法事件/不支持 schema 进 DLQ、pending XCLAIM 重试与超限 DLQ、spool 补投、`run_worker` 优雅停机、默认 `block_ms=2000` 空流 BLOCK 等待与延迟事件消费回归（BUG-085））、`tests/worker_fx.rs`（迁移 0043 幂等/COMMENT/CHECK、`fx_state` 驱动 gateway `fx_revision`、mock HTTP 抓取、手动覆盖、加价重算、revision、Redis、失败保留、stale 节流、空态、超时、无 URL 手动汇率）、`tests/worker_reconcile.rs`（热键修复并轮换 mf-gen/保留 TTL、BUG-083 gateway RESERVE/COMMIT/REFUND Lua 复刻校验 commit 700,000 / refund 1,000,000、不变量告警、孤儿回收幂等、未过期 rsv 保留、24h 用量不一致告警）。测试使用隔离 PG 库（`MF_TEST_DATABASE_URL`）与隔离 Redis db 13（`MF_TEST_REDIS_URL`，租约串行并 FLUSHDB 清理）。

## 租户折扣批次与多模型配置（0048）

- 迁移 `0048_tenant_discount_batch.sql`（`0001~0047` 未改动，幂等）：`tenant_discounts` 新增 `batch_id uuid NOT NULL DEFAULT gen_random_uuid()`、索引 `tenant_discounts_batch_idx` 与中文注释；历史数据按同 `(tenant_id, channel_id, channel_key_id, discount_bp, status, created_at)`（同事务批量创建共享 `created_at`）回填为同一批次，`md5(...)::uuid` 作为确定性批次 ID。
- 列表 `GET /api/admin/v1/tenant-discounts` 按批次聚合分页（`total` 为批次数，`page_size` 按批次计）：每项返回 `batch_id`、`tenant_id`/`tenant_name`、`models[{id,alias_id,model_name}]`、渠道/上游 Key、`discount_bp`、`status`、`created_at`、`updated_at`；关键字/状态筛选命中批次内任一行时返回该批次全部模型。
- 写入：`POST /api/admin/v1/tenant-discounts/batch` 创建批次（`alias_ids` 去重后至少 1 个，事务内逐模型校验并插入）；`GET /api/admin/v1/tenant-discounts/batches/{batch_id}` 查询单批次；`PATCH .../batches/{batch_id}` 事务内整体更新租户/渠道/上游 Key/折扣/状态并按 `alias_ids` 增删模型（先删除被移除模型，再更新剩余行公共字段，最后插入新增模型；唯一约束冲突返回 `409` 并回滚）；`DELETE .../batches/{batch_id}` 整批删除。单行 `POST/GET/PATCH/DELETE /{id}` 路由已移除。
- 审计：`tenant_discount_batch_created`、`tenant_discount_updated`、`tenant_discount_deleted`，`target_id` 为 `batch_id`，`detail` 记录 `batch_id`/`alias_ids`/`model_names`/`count` 与作用域字段。
- 网关快照与计费匹配仍按 `tenant_discounts` 行读取（`gateway/repository.rs` 显式列不含 `batch_id`），`batch_id` 仅用于管理端聚合展示与批次写入。

## 本地门禁

在仓库根目录执行：

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

REQ-045/REQ-042 后端测试：`cargo test -p mf-admin -p mf-billing`（设置隔离维护库 `MF_TEST_DATABASE_URL`；运行 `req042_versions`/`req045_capabilities` 等集成测试）。

环境变量、迁移与本地启动说明见仓库根 `README.md`。

## 路由目标归一化目标上游协议（REQ-059）

- 迁移 `0044_route_target_normalize_targets.sql`（`0001~0043` 未改动，可幂等重跑）：`route_targets` 新增 `normalize_targets jsonb NOT NULL DEFAULT '{}'::jsonb`，CHECK 约束要求为 JSON object（`route_targets_normalize_targets_object_check`），中文 COMMENT 说明 `{入口协议: 目标上游协议}`；既有行自动获得 `{}`。
- 路由目标 API（`modules/route_targets/{dto,repository,service,validation}.rs`）：`Create/UpdateRouteTargetRequest` 新增 `normalize_targets: Option<BTreeMap<String, String>>`（`deny_unknown_fields` 保持；反序列化拒绝重复 key/非字符串/非对象，非法请求 `400 invalid_request`）。校验规则：key ∈ `openai_chat/openai_responses/anthropic_messages/gemini_generate_content`，value 非空且属于该路由 `protocols`（create 省略或显式 `null` 默认 `{}`；update 省略保持原值，显式 `{}` 清空；PATCH 收窄 `protocols` 导致既有映射失效时需同时提交合法 `normalize_targets`，否则 `400`）。响应/嵌套列表/全局列表/审计 detail 与 `changed_fields` 均含 `normalize_targets`；`model_versions` 复制路由时同步复制该列。
- 网关快照（`modules/gateway/{dto,repository,service}.rs`）：`aliases[].routes[]` 新增 `normalize_targets`（JSON object，缺省 `{}`），SQL 查询与 `SnapshotAliasRoute` 同步返回；`snapshot_hash` 随之覆盖该字段。
- 测试：`tests/req059_route_target_normalize_targets.rs`（隔离库，设置 `MF_TEST_DATABASE_URL` 时运行）覆盖目录版本 1..44、fresh 1..44 ×2 幂等、upgrade 1..43→44 + 0044 原文重跑×2 幂等、列类型/非空/默认 `{}`/object CHECK/中文 COMMENT、create/update/list/global/快照返回 `normalize_targets`、省略默认 `{}`、PATCH 省略保留原值、非法 key/value/空值/非字符串/重复 key/非对象/收窄失配 400、审计 detail 与 `changed_fields`；`tests/req042_versions.rs` 断言版本复制保留 `normalize_targets`；各既有迁移版本断言同步为 44，`req037_gateway_snapshot` 断言快照路由默认 `normalize_targets={}`。
