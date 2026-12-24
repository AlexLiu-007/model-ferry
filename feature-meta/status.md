# REQ-018 状态

- 需求：租户禁用级联 + 启用选择恢复（迁移 0008）及 BUG-019/BUG-020 轻量修复
- 分支：`feature/REQ-018`（基线 `45e9454`，其父 `develop @ de7103c`）
- 状态：开发完成（待 QA）
- 更新：2026-12-24
- 范围：
  - 后端：`backend/migrations/0008_user_disabled_reason.sql`；`modules/tenants/{dto,repository,service}.rs`（级联/选择恢复/disabled-users）；`modules/users/{repository,service}.rs`（`manual` 原因、`disabled_reason` 字段/审计）；`api/routes/admin/tenants.rs`（`GET /{id}/disabled-users`）；5 条单元测试。
  - 前端 admin：`api/{tenants,users}.ts`、`features/tenants/{TenantsPage,EnableTenantModal}.tsx`、`features/users/UsersPage.tsx`、3 条 Vitest；移除既有 10s 单测超时覆盖以使用 30s 配置（BUG-019）。
  - 前端 portal：`pages/MembersPage.tsx`（`Space.Compact` 替换 `Input addonAfter`，BUG-020；成员禁用原因 Tag）、`api/invites.ts`。
  - 文档：根 `README.md`、`backend/README.md`、`frontend/README.md`、`CHANGELOG.md`。
- 依赖：无新增依赖；未引入 Redis；未改 `0001~0007` 迁移。
- 测试：后端 workspace 31 全过（既有 26 + 新增 5）；admin 18 全过（既有 15 + 新增 3）；portal 3 全过。
- 门禁：后端 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace` 全绿（共享 `code/target` 的 `mf-admin.exe` 被运行中进程占用，改用 worktree 本地 `target/`）；前端 `npm run typecheck`、`lint`、`test:admin`、`test:portal`、`build:admin`、`build:portal` 全绿。
- 待 QA：迁移 0008 真实 PG 结构/CHECK/注释/存量 NULL；禁用级联与手动原因保留；启用选择恢复（默认全选连带、手动默认不勾、空选不恢复、跨租户 400 回滚、active id 忽略）；disabled-users 排序/404；权限 401/403/404/400；浏览器弹窗勾选与恢复、原因列/Tag、BUG-019 并发稳定性、BUG-020 dev console=0；REQ-017 portal 回归。
