# REQ-008 状态

- 需求：充值审核与调账（迁移 0009 + 后端）；前端为片②，下一会话处理
- 分支：`feature/REQ-008`（基线 `26fe532`，父 `develop @ 9f7c943`）
- 状态：开发中（后端片完成，前端片待做）
- 更新：2026-12-24
- 范围（本次）：
  - 后端迁移：`backend/migrations/0009_recharge_orders.sql`（`recharge_orders` + `recharge_attachments`，CHECK/FK/索引/中文注释；未改 `0001~0008`）。
  - 后端模块：`modules/recharge/{mod,dto,repository,service,validation}.rs`；portal `api/routes/portal/recharge.rs`（提交/列表/详情/附件下载）；admin `api/routes/admin/recharge.rs`（列表/详情/附件下载/approve/reject）；`api/routes/admin/wallets.rs` 增 `POST /tenants/{id}/wallet/adjust`。
  - 账本：approve 幂等键 `recharge:{order_id}`；adjust 可选 8~128 字符幂等键（缺省 `adjust:{uuid}`）；钱包写只经 `wallets::ledger::append_entry`；负数调账不得使余额为负。
  - 审计：`recharge_submitted`/`recharge_approved`/`recharge_rejected`/`wallet_adjusted`（带 `request_id`/`ip_address`，不含附件内容）。
  - 文档：根 `README.md`、`backend/README.md`、`CHANGELOG.md`。
- 依赖：无新增依赖（复用 workspace `base64 0.22`）；未引入 Redis/对象存储；未改 `0001~0008`。
- 测试：后端新增 8 条（validation 7 + 审核幂等键格式 1）；既有 31 条保持通过。
- 门禁：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`（worktree 本地 `target/`）。
- 待片②：portal `/recharge` 页（申请/列表/详情/凭证下载）、admin `/recharges` 页（筛选/详情/通过/驳回）、钱包页调账弹窗、`src/api/recharge.ts`、前端测试与 `frontend/README.md`。
- 待 QA：迁移 0009 真实 PG 结构/CHECK/FK/索引/注释；AC-002~AC-007 集成（附件边界、三角色可见性、审核幂等/账本不变量、驳回不动钱包、调账正负/超额/幂等、审计 IP）；AC-008 浏览器 E2E；REQ-007/017/018 回归。
