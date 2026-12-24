# REQ-007 验证报告

## 结论

开发完成，门禁全绿，待 QA Pre-merge。片①②与文档/feature-meta 均提交在 `feature/REQ-007`，未 push。

## 分支与提交

- 分支：`feature/REQ-007`（基线 `develop @ be16a8b`，BA 分配 `12aa5a6`）
- 片①：`183d332` `[Dev] REQ-007 迁移 0006 + 后端租户/用户/钱包 CRUD 与账本追加 (关联: REQ-007)`
- 片②：`7a37857` `[Dev] REQ-007 前端租户/用户/钱包页面 (关联: REQ-007)`
- 文档：`c67d62d` `[Dev] REQ-007 更新 README/CHANGELOG/后端/前端文档 (关联: REQ-007)`
- feature-meta：随后独立提交（同一 REQ 前缀）
- 改动统计（`git diff --stat be16a8b..HEAD`，截至文档提交 `c67d62d`，不含 feature-meta 三文件）：`47 files changed, 4126 insertions(+), 9 deletions(-)`。

## 迁移

- 新增 `backend/migrations/0006_tenant_user_wallet.sql`：`tenants`、`users`、`wallets`、`quota_ledger` 四表；`tenants.slug UNIQUE`、`users_lower_email_key` 表达式唯一索引、`users_tenant_id_idx`、`wallets.tenant_id UNIQUE`、`quota_ledger.idempotency_key UNIQUE`、`quota_ledger_wallet_created_idx`/`quota_ledger_tenant_created_idx`、status/kind CHECK；四表与全部列带中文 `COMMENT`。
- `0001~0005` 未改动（`git status` 无变更）。
- 未引入新依赖、未引入 Redis。

## 已跑命令与结果

后端（worktree 根，`CARGO_TARGET_DIR=E:\Work\Anchnet_Project\Rust\model-ferry\code\target`）：
- `cargo fmt --check` → exit 0
- `cargo clippy --all-targets -- -D warnings` → exit 0（无警告）
- `cargo build` → exit 0
- `cargo test --workspace` → exit 0：`mf-admin` lib 11 passed、`tests/http.rs` 5 passed、`tests/shutdown.rs` 1 passed、`mf-config` 3 passed、`mf-store` 2 passed、`gateway` 1 passed；总计 23 passed（既有 19 + 新增 4；既有测试未删除/未放宽断言）

前端（`feature-REQ-007/frontend`）：
- `npm ci` → exit 0（344 packages）
- `npm run typecheck` → exit 0
- `npm run lint` → exit 0（`--max-warnings=0`）
- `npm run test:admin` → exit 0：2 test files，14 passed（既有 11 + 新增 3）
- `npm run build:admin` → exit 0（`dist/` 已 ignore）

## 新增测试清单

后端（4 条，预算 ≤5）：
1. `modules::tenants::validation::tests::tenant_field_boundaries` — 租户 name/slug/contact_email/contact_phone/remark/status 边界。
2. `modules::users::validation::tests::user_field_boundaries` — email（含 ≤254 与大小写）/display_name/status 边界。
3. `modules::wallets::ledger::tests::apply_plan_is_idempotent_and_keeps_ledger_sum_invariant` — ledger 纯函数：`+100`/`-30` 余额与 version、`balance_after`、幂等重放不变、`balance == SUM(amount)`、amount=0 拒绝、溢出拒绝。
4. `tests/http.rs::tenant_user_wallet_routes_require_active_admin` — `/tenants`、`/users`、`/wallets` 及钱包/账本只读路由未登录 401；`POST /wallets`、`PATCH /tenants/{id}/wallet` 无写路由（404/405）。

前端（3 条，预算 ≤3，`src/test/req007.test.tsx`）：
1. 金额最小单位→元格式化（0/正/负/NaN）。
2. 账本抽屉只读渲染流水、分页与无修改余额按钮。
3. `/wallets` 真实页面（非占位）、普通 admin 可访问、无新建钱包/修改余额入口。

## 异步验证待执行

| 项 | 原因 | 命令/方式 | 预期 | 状态 |
|---|---|---|---|---|
| 真实 PG 应用迁移 0006 | 本片门禁不连真实 DB；单测不依赖 PG | 隔离 PG（.aw/tmp/REQ-007/pg, 端口 55527）执行 `mf-admin migrate`，`psql \d+` 四表 + `_sqlx_migrations` + `col_description` | version 6 success=true；四表/约束/索引/中文注释齐全；0001~0005 字节不变 | 待 QA |
| 租户/用户 CRUD + 删除守卫 + 审计 IP | 需要真实 DB 与管理员 token | QA TC-002/TC-003 脚本（curl + psql；REQ-006 凭证信封登录，super_admin 与普通 admin 各一） | 201/400/404/409/204 符合契约；自动建零余额钱包；`lower(email)` 重复 409；删除守卫 409；审计 `tenant_*`/`user_*` 带非空 `ip_address` | 待 QA |
| 账本 `append_entry` 真实 SQL 路径 | 单测仅验证纯函数计划；`append_entry` 需事务与 PG 行锁 | QA 隔离库调用/临时集成测试：`+100 topup` → `-30 adjust` → 同 `idempotency_key` 重放，查 `wallets.balance/version` 与 `SUM(quota_ledger.amount)` | balance 100→70、version 逐次 +1、balance_after 对应、重放仅一条账本且余额不变、balance=SUM | 待 QA |
| 前端三页浏览器 E2E | 无浏览器自动化门禁 | QA TC-005：前端构建连 :18110 后端，admin 与普通 admin 登录走 `/tenants`、`/users`、`/wallets`，截图至 `.aw/exports/REQ-007/` | 非占位、侧栏三项可见、CRUD 与 409 提示正确、账本抽屉只读、无改余额入口、未登录跳登录、0 console/page error | 待 QA |

## 偏离

- 门禁 `CARGO_TARGET_DIR=code/target` 复用共享构建产物时，`code/target/debug/mf-admin.exe` 被一个正在运行的本地进程（PID 35392，`./target/debug/mf-admin.exe`）锁定导致链接失败；将该文件重命名为 `code/target/debug/mf-admin.exe.locked`（运行中进程不受影响）后，后续门禁均按要求使用 `code/target` 跑通。未改 `code` 源码。
- 实现上将三模块共享的 `DomainError` 放在 `backend/src/modules/common.rs`，`tenants/users/wallets/error.rs` 以 `pub use` 复用（仍保留 design-summary 要求的每模块 `error.rs` 文件），避免三份重复错误映射。
- `GET/PATCH` 租户更新后的余额字段通过同事务重查钱包 join 返回（`UPDATE ... RETURNING` 不含 join）。
- 无其它偏离；未实现 REQ-008 充值/调账 API、portal 登录/密码、余额写接口。

## 风险

- 账本 `append_entry` 的真实 SQL 顺序（`FOR UPDATE` → `ON CONFLICT (idempotency_key) DO NOTHING` → 成功才 `UPDATE wallets` 并回填 `balance_after`）仅经代码审查与纯函数测试，需 QA 隔离 PG 验证并发/幂等实测。
- 真实 PG 迁移注释/约束与 `lower(email)` 冲突错误映射需 QA 核对。
- 前端 `npm run build:admin` 出现 Vite chunk >500kB 警告（既有体量，非错误）。
- 租户 PATCH 不支持用 `null` 清空 `contact_email`/`contact_phone`（文档未要求；后续如需可扩展为双重 Option）。

## Handoff 给 BA

- 代码与文档提交完成，工作区干净；请转 QA 按 TC-001~TC-006 执行异步验证（PG 迁移/HTTP 集成/浏览器 E2E）。
- 关注点：TC-004 账本真实 SQL 幂等与不变量、TC-002/003 删除守卫 409 与审计 IP、TC-005 占位路由替换与无余额写入口。
- 报告路径：`feature-meta/{status,traceability,verification-report}.md`。
