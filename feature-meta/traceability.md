# REQ-018 追溯矩阵

| AC | 代码位置 | 测试 | 未验证 |
|---|---|---|---|
| AC-001 迁移 0008（`users.disabled_reason` 可空 + CHECK + 中文注释；0001~0007 不变） | `backend/migrations/0008_user_disabled_reason.sql` | 文件核对；门禁后 `git status` 确认 0001~0007 未改 | 真实 PG `_sqlx_migrations` version 8、`\d+ users` CHECK/注释、存量 NULL（QA psql） |
| AC-002 禁用租户级联（仅 active、手动禁用不覆盖、幂等、审计） | `modules/tenants/service.rs::update`、`repository::{disable_active_users,find_tenant_for_update}` | `tenants::service::tests::{classifies_status_transitions,builds_users_restored_audit_detail}` | 真实 DB 级联行数、重复禁用不重复级联、`tenant_disabled` 审计 cascaded_users/ip、portal 403（QA HTTP） |
| AC-003 启用选择恢复（默认/所选/空选/跨租户 400 回滚） | `modules/tenants/service.rs::update`、`repository::{count_tenant_users_by_ids,restore_disabled_users,list_disabled_users}`、`api/routes/admin/tenants.rs::disabled_users` | `tenants::service::tests::{normalizes_restore_ids_dedup_and_order,update_request_has_fields_including_restore_ids}` | disabled-users 排序/404、DB 恢复与回滚、audit `tenant_enabled`/`users_restored`、active id 忽略（QA HTTP） |
| AC-004 手动禁用原因 + 列表字段 | `modules/users/service.rs::update/manual_disabled_reason`、`repository::{UserSummary,TenantMemberSummary,update_user}` | `users::service::tests::maps_status_to_manual_disabled_reason` | 真实 PATCH 写 `manual`/清空、两个列表响应字段、租户禁用期间手动启用（QA HTTP） |
| AC-005 权限/校验 | `api/routes/admin/tenants.rs`（`AdminAuth`）、`UpdateTenantRequest` `deny_unknown_fields` | `tests/http.rs::tenant_user_wallet_routes_require_active_admin`（既有） | portal token/无 token 401、未知租户 404、非 UUID/未知字段 400、普通 admin 200（QA HTTP） |
| AC-006 前端 admin 弹窗/原因列 + portal 展示 | `frontend/apps/admin/src/features/tenants/{TenantsPage,EnableTenantModal}.tsx`、`features/users/UsersPage.tsx`、`frontend/apps/portal/src/pages/MembersPage.tsx` | `admin/src/test/req018.test.tsx` 3 条：停用确认文案、启用默认勾选与提交、用户页原因 Tag；`req017.test.tsx` 既有 | 浏览器真实租户禁用/启用恢复、空选不恢复、截图、console/page error=0（QA） |
| AC-007 BUG-019/BUG-020 | `admin/src/test/app.test.tsx`（移除 10s 覆盖）、`apps/admin/vite.config.ts`（既有 30s）、`portal/src/pages/MembersPage.tsx`（`Space.Compact`） | `npm run test:admin` 18/18（含并发资源竞争场景近似）；`test:portal` 3/3；构建 | CPU 满载并发正式复验；dev console 无 addonAfter 告警（QA 浏览器） |
| AC-008 门禁/回归/文档 | 全仓；`README.md`、`backend/README.md`、`frontend/README.md`、`CHANGELOG.md` | 门禁全部 exit 0；既有断言未放宽/删除 | `/livez` `/readyz`、REQ-017 portal 注册/登录/邀请回归由 QA/CI 覆盖 |
