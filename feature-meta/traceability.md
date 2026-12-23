# REQ-002 追溯性矩阵

- 分支：`feature/REQ-002`（基线 `develop @ f52ee72`，BA 分配提交 `a2ac334`）
- 实现提交：`fb5e4a4`（迁移）、`55c9454`（Schema 约定 + CHANGELOG）

| AC | 代码位置 | 自动化测试 | 手工/异步验证 | 状态 |
|----|----------|------------|---------------|------|
| AC-001 新迁移可升级现有库且不破坏已应用迁移 | `backend/migrations/0002_schema_comments.sql`（新增，仅 `COMMENT ON`）；`backend/migrations/0001_admin_foundation.sql` 未修改（blob `239f23c631446eca26e25919ed923182228078ba` 与 `f52ee72` 一致） | 不新增（按 D3 决策 / 任务卡约束） | 隔离临时 PG 17.10（端口 55452）：空库 `mf-admin migrate` exit 0，`_sqlx_migrations` 含 0001、0002 且 `success=t`；模拟升级（删 version=2 记录后重跑 migrate）exit 0，0001 checksum 不变，0002 重新应用成功；真实库 `model-ferry` 仅只读查询（当前仍只有 0001，未写入） | 已验证（空库 + 隔离升级模拟）；真实克隆库升级由 QA TC-001 执行 |
| AC-002 三张表的表注释与全部列注释完整、语义清晰 | `backend/migrations/0002_schema_comments.sql`：3 条表注释 + 23 条列注释（`admin_users` 8、`admin_sessions` 6、`audit_logs` 9，逐列对照 0001 DDL） | 不新增（D3） | `pg_attribute` + `col_description`：每表 columns/missing = 8/0、6/0、9/0，合计 23 列缺失 0；空/NULL 明细 0 行；非中文或占位符 0 行；全部注释已打印人工阅读（密码哈希、角色、状态、过期/撤销时间、JSONB 详情、请求 ID、各时间戳语义均与列含义一致） | 已验证（完整性 + 中文/占位符机器断言；语义由人工阅读，QA 复核） |
| AC-003 规范文档已更新 | `backend/README.md`「Schema 注释约定」；`CHANGELOG.md` Unreleased/Added 两条 | 不自动化（手工静态核对） | README 三条约定齐全（建表/加列必须同迁移 `COMMENT ON` 中文注释；迁移发布后不可修改只能新增；缺注释视为缺陷 P2），另注明 `sqlx::migrate!` 编译期嵌入需重建二进制；与 `BA/decisions/ADR-001-modelferry-architecture.md` §11.4 一致；CHANGELOG Unreleased 已记录 | 已验证（静态核对） |
| AC-004 工程门禁不退化 | 未改 Rust 源码、未改依赖、未新增测试 | `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 均 exit 0（4 条既有测试 PASS） | `git diff --check` exit 0；0002 非 COMMENT 语句行数为 0；无 TODO/FIXME/占位符；`Cargo.toml`/`Cargo.lock` 无 diff；`cargo build -p mf-admin` exit 0（重建二进制以嵌入 0002） | 已验证 |

## 新增自动化测试清单

本 REQ 无新增自动化测试（决策 D3：纯 DDL 元数据变更，由 QA/SQL 在 PostgreSQL 上验证）；既有 4 条测试保持通过：

1. `crates/mf-store/src/lib.rs::tests::writer_and_reader_targets`
2. `backend/tests/http.rs::livez_ok_and_readyz_unavailable_without_database`
3. `backend/tests/http.rs::error_envelope_and_request_id_propagation`
4. `backend/tests/shutdown.rs::shutdown_timeout_starts_only_after_signal`
