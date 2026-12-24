# REQ-008 状态

- 需求：充值审核与调账（迁移 0009 + 后端 + 前端）
- 分支：`feature/REQ-008`（基线 `26fe532`，父 `develop @ 9f7c943`）
- 状态：开发中（前后端片完成，待 QA）
- 更新：2026-12-24
- 范围：
  - 后端迁移：`backend/migrations/0009_recharge_orders.sql`（`recharge_orders` + `recharge_attachments`，CHECK/FK/索引/中文注释；未改 `0001~0008`）。
  - 后端模块：`modules/recharge/{mod,dto,repository,service,validation}.rs`；portal `api/routes/portal/recharge.rs`（提交/列表/详情/附件下载）；admin `api/routes/admin/recharge.rs`（列表/详情/附件下载/approve/reject）；`api/routes/admin/wallets.rs` 增 `POST /tenants/{id}/wallet/adjust`。
  - 账本：approve 幂等键 `recharge:{order_id}`；adjust 可选 8~128 字符幂等键（缺省 `adjust:{uuid}`）；钱包写只经 `wallets::ledger::append_entry`；负数调账不得使余额为负。
  - 审计：`recharge_submitted`/`recharge_approved`/`recharge_rejected`/`wallet_adjusted`（带 `request_id`/`ip_address`，不含附件内容）。
  - 前端 portal：`/recharge` 页（金额/流水号/备注/凭证表单，≤3×2 MiB base64，列表状态筛选/分页，详情抽屉与凭证下载）、`api/recharge.ts`、`utils/money.ts`、导航与路由。
  - 前端 admin：`/recharges` 页（状态/租户/关键字筛选、表格、详情抽屉、凭证下载、通过确认、驳回备注必填）、`features/wallets/AdjustWalletModal.tsx` 与钱包页「调账」入口、`api/recharge.ts`、`utils/money.ts`、路由与占位过滤。
  - 文档：根 `README.md`、`backend/README.md`、`frontend/README.md`、`CHANGELOG.md`。
- 依赖：无新增依赖（复用 workspace `base64 0.22`）；未引入 Redis/对象存储；未改 `0001~0008`。
- 测试：后端新增 8 条（validation 7 + 审核幂等键格式 1）；前端新增 4 条（portal 金额工具 + 充值表单校验，admin 审核通过/驳回备注 + 调账弹窗校验）；既有后端 31、前端 admin 18、portal 3 保持通过。
- 门禁：后端 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`；前端 `npm run typecheck`、`npm run lint`、`npm run test:admin`（20）、`npm run test:portal`（5）、`npm run build:admin`、`npm run build:portal`。
- 修复（QA pre-merge）：BUG-021 充值提交路由 body limit 放宽到 12 MiB（单文件解码后仍 2 MiB）；BUG-022 portal 已认证端点 401/403 语义（用户禁用 `403 account_disabled`、租户禁用 `403 forbidden`、无效/撤销会话仍 401、logout 允许禁用用户撤销）；后端新增 2 条单测 + 1 条 HTTP 测试（共 42）。
- 待 QA：迁移 0009 真实 PG 结构/CHECK/FK/索引/注释；AC-002~AC-007 集成（附件边界、三角色可见性、审核幂等/账本不变量、驳回不动钱包、调账正负/超额/幂等、审计 IP）；AC-008 浏览器 E2E（portal 充值 → admin 审核 → 调账）；REQ-007/017/018 回归。
