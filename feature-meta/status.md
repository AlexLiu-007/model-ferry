# REQ-017 状态

- 需求：门户开放租户注册 + 租户成员邀请（portal 首切片，ADR-006 重写版）
- 分支：`feature/REQ-017`（基线 `4124311`，其父 `develop @ a6fd028`）
- 状态：开发中（前后端片完成，待 QA）
- 更新：2026-12-24
- 范围（片①，后端）：`backend/migrations/0007_portal_registration.sql`；`modules/{portal_auth,tenant_invites,tenants,users,auth}`；`api/routes/portal/{mod,auth,tenant}.rs`；`api/middleware/{rate_limit,bearer}.rs`；`api/error.rs`；`api/routes/admin/{users,tenants}.rs` 收敛；`crates/mf-config`（`PORTAL_PUBLIC_URL`）；README/backend README/`.env.example`/CHANGELOG。未改 `frontend/`、未改 0001~0006。
- 范围（片②，前端）：新建 `frontend/apps/portal`（注册/登录/概览/成员与邀请，token key `mf_portal_token`，端口 5174，复用 shared-*）；`frontend/apps/admin` 收敛（租户页无新建+只读成员抽屉，用户页只读+启停仅提交 `status`、展示 role/注册时间，移除新建/编辑/删除入口与 API）；根脚本 `dev:portal`/`build:portal`/`test:portal`/`preview:portal`，typecheck/lint 覆盖 portal；`frontend/README.md`、`CHANGELOG.md`。
- 依赖：无新增依赖；未引入 Redis。
- 测试：后端 workspace 26 全过（既有 22 + 新增 4：admin/portal 角色白名单、租户注册字段与自动 slug 候选、邀请 token 哈希/TTL/状态/邮箱/链接规则、可控时钟滑窗限流）；`tests/http.rs` 对已移除的 `POST /admin/v1/users|tenants` 改为断言 404/405，并新增 portal 明文密码 400 断言（测试条数不变）。
- 前端测试：admin 15 全过（既有 14 + 新增 1 条收敛渲染/启停）；portal 3 全过（租户注册校验与凭证信封、邀请注册信息预填/无效提示、owner 邀请链接复制与 member 无权限）。
- 门禁：后端 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo build`、`cargo test --workspace`（因共享 `code/target` 中 `mf-admin.exe` 被占用，在 worktree 本地 `target/` 执行）；前端 `npm run typecheck`、`npm run lint`、`npm run test:admin`、`npm run test:portal`、`npm run build:admin`、`npm run build:portal` 全绿（exit 0）。
- 待 QA：迁移 0007 真实 PG 结构/注释/索引/CHECK/存量回填；开放注册、邀请生命周期（重放/撤销/过期/邮箱不匹配）、登录/会话/停用、429、审计 IP、token 隔离的真实 HTTP 集成；portal/admin 浏览器 E2E（TC-007）与截图。
- 未做（按决策）：邮件/找回密码/OAuth/租户转让/退出/移除成员；租户禁用级联与启用恢复（REQ-018）；API Key（REQ-019）。
- 最终 HEAD 以 `git log -1` 为准。
