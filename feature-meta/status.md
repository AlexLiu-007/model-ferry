# REQ-007 状态

- 需求：REQ-007 租户 / 用户 / 钱包管理（全栈）
- 分支：`feature/REQ-007`（基线 `develop @ be16a8b`，BA 分配提交 `12aa5a6`）
- 状态：开发完成，待 QA Pre-merge（后端/前端门禁已跑；真实 PG 迁移、HTTP 集成、浏览器 E2E 由 QA 验证）
- 更新：2026-12-24
- 范围：`backend`（迁移 0006、`modules/{tenants,users,wallets}`、`api/routes/admin/{tenants,users,wallets}.rs`、审计、ledger 追加函数与单测）、`frontend/apps/admin`（`api/{tenants,users,wallets}.ts`、`features/{tenants,users,wallets}`、路由/导航/占位过滤）、README/CHANGELOG/backend README/frontend README、`feature-meta`
- 依赖：无新增依赖；未引入 Redis
- 测试：后端 workspace 全过（既有 18 + 新增 4：租户字段校验、用户字段校验、ledger 幂等/不变量纯函数、新路由鉴权）；前端 14 条全过（既有 11 + 新增 3：金额格式化、账本只读抽屉、钱包真实页面/普通管理员可访问）
- 门禁：后端 fmt/clippy -D warnings/build/test 全绿；前端 typecheck/lint/test:admin/build:admin 全绿（详见验证报告）
- 待 QA：真实 PG 应用迁移 0006 并核对四表结构/注释/约束/索引；CRUD/删除守卫/审计 IP/账本幂等与 `balance = SUM(amount)` 真实库集成；浏览器三页 CRUD 与截图；见验证报告
- 最终 HEAD 以 `git log -1` 为准
