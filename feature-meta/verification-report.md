# REQ-018 验证报告

## 结论

开发完成，双端门禁全绿，待 QA Pre-merge。改动提交在 `feature/REQ-018`，未 push。

## 分支与提交

- 分支：`feature/REQ-018`（基线 `45e9454`，父 `develop @ de7103c`）
- 提交：`[Dev] REQ-018 迁移 0008 + 租户禁用级联/启用选择恢复 + admin 弹窗/原因列 + BUG-019/020 修复 (关联: REQ-018)`（哈希见 `git log -1`）
- 改动统计：见 `git diff --stat 45e9454..HEAD`。

## 迁移与契约

- 新增 `backend/migrations/0008_user_disabled_reason.sql`：`users.disabled_reason text` 可空 + `CHECK (disabled_reason IN ('manual','tenant_disabled'))` + 中文列注释；`0001~0007` 未改，无新表。
- `PATCH /api/admin/v1/tenants/{id}`：`status` 实际变更时同事务级联/恢复；`restore_user_ids` 纳入 `has_fields`；跨租户 id 返回 `400 invalid_request` 并回滚；同状态不处理。
- 新增 `GET /api/admin/v1/tenants/{id}/disabled-users`；`UserSummary`/`TenantMemberSummary` 增加 `disabled_reason`。
- `PATCH /api/admin/v1/users/{id}` 禁用写 `manual`、启用清空；审计 `user_updated` 增加 `disabled_reason`。
- 审计动作：`tenant_disabled`（`cascaded_users`）、`tenant_enabled`、`users_restored`（`user_ids`/`restored`），均带 `request_id`/`ip_address`。

## 前端

- admin：停用固定确认文案；`EnableTenantModal` 拉取 disabled-users、`tenant_disabled` 默认勾选、manual/NULL 默认不勾、全选/清空/已选数、空选提交 `[]`、加载/提交禁用按钮；用户页「禁用原因」Tag。
- portal：邀请链接 `Space.Compact`（BUG-020）；成员列表禁用原因 Tag。
- BUG-019：移除 admin 既有用例的 10s 单测超时覆盖，使用 `vite.config.ts` 的 30s `testTimeout`；`npm run test:admin` 18/18。

## 门禁（最后一次编辑后执行）

- `cargo fmt --all -- --check`：exit 0
- `cargo clippy --workspace --all-targets -- -D warnings`：exit 0
- `cargo build --workspace`：exit 0
- `cargo test --workspace`：exit 0；lib 20 + http 5 + shutdown 1 + mf-config 3 + mf-store 2 = 31（既有 26 + 新增 5）
- `npm run typecheck`：exit 0
- `npm run lint`：exit 0
- `npm run test:admin`：exit 0；4 文件 18 测试（既有 15 + 新增 3）
- `npm run test:portal`：exit 0；3 测试
- `npm run build:admin`：exit 0
- `npm run build:portal`：exit 0

说明：共享 `code/target` 的 `mf-admin.exe` 被运行中进程占用，后端门禁在 worktree 本地 `target/` 执行；前端命令经 Node/npm CLI 执行（PATH 含 Windows 格式 node 目录）。

## 新增测试

- 后端 5：状态变更分类、restore id 去重/保序、`users_restored` 审计 detail、`has_fields` 含 `restore_user_ids`、用户状态→`manual` 原因映射。
- admin 3：停用确认固定文案、启用弹窗默认勾选与所选 `restore_user_ids` 提交、用户页原因 Tag。

## 未验证 / 异步验证待执行

- 真实 PG 迁移 0008、级联/恢复 SQL、跨租户 400 回滚、审计 IP（QA 隔离实例）。
- 403/404/400/401 权限矩阵与 disabled-users 排序。
- 浏览器 E2E（admin 弹窗勾选/恢复、portal 原因 Tag、BUG-020 dev console=0、BUG-019 CPU 并发）与截图。
- REQ-017 portal 路由回归由 QA/CI 覆盖。

## 偏离

无。

## 风险

- 启用恢复校验与更新在同一事务，跨租户 id 整单失败；路由顺序依赖 axum 0.8 静态段优先，需 QA 路由实测。
- NULL 原因的 disabled 用户按手动禁用处理（默认不勾、可勾选恢复），旧数据无需回填。
- BUG-019 为超时缓解（30s），极端资源竞争仍可能抖动，需 QA 记录。
