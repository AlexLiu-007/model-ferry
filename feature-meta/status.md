# REQ-017 状态

- 需求：门户开放租户注册 + 租户成员邀请（portal 首切片，ADR-006 重写版）
- 分支：`feature/REQ-017`（基线 `4124311`，其父 `develop @ a6fd028`）
- 状态：开发中（后端片①完成，前端片②待做）
- 更新：2026-12-24
- 范围（片①）：`backend/migrations/0007_portal_registration.sql`；`modules/{portal_auth,tenant_invites,tenants,users,auth}`；`api/routes/portal/{mod,auth,tenant}.rs`；`api/middleware/{rate_limit,bearer}.rs`；`api/error.rs`；`api/routes/admin/{users,tenants}.rs` 收敛；`crates/mf-config`（`PORTAL_PUBLIC_URL`）；README/backend README/`.env.example`/CHANGELOG。未改 `frontend/`、未改 0001~0006。
- 依赖：无新增依赖；未引入 Redis。
- 测试：后端 workspace 26 全过（既有 22 + 新增 4：admin/portal 角色白名单、租户注册字段与自动 slug 候选、邀请 token 哈希/TTL/状态/邮箱/链接规则、可控时钟滑窗限流）；`tests/http.rs` 对已移除的 `POST /admin/v1/users|tenants` 改为断言 404/405，并新增 portal 明文密码 400 断言（测试条数不变）。
- 门禁：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo build`、`cargo test --workspace`（详见验证报告/提交）。因共享 `code/target` 中 `mf-admin.exe` 被运行中进程占用，门禁在 worktree 本地 `target/` 执行（源码与命令一致）。
- 待 QA：迁移 0007 真实 PG 结构/注释/索引/CHECK/存量回填；开放注册、邀请生命周期（重放/撤销/过期/邮箱不匹配）、登录/会话/停用、429、审计 IP、token 隔离的真实 HTTP 集成；portal/admin 前端片②完成后浏览器 E2E。
- 未做（按决策）：前端 `apps/portal`、admin 前端收敛（片②）；邮件/找回密码/OAuth/租户转让/退出/移除成员；租户禁用级联与启用恢复（REQ-018）；API Key（REQ-019）。
- 最终 HEAD 以 `git log -1` 为准。
