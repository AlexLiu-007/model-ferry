# REQ-014 状态

- 需求：REQ-014 管理员账号管理（后端，仅超级管理员）
- 分支：`feature/REQ-014`（基线 `develop @ b68cc32`，worktree 起点含 BA 分配提交 `4e35e93`）
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 实现提交：`8bcb934`（`[Dev] 实现管理员账号管理后端 API (关联: REQ-014)`，12 files）
- 文档提交：`c32a19f`（`[Dev] 补充管理员账号管理文档 (关联: REQ-014)`）；本文件所在提交记录 feature-meta，最终 HEAD 以 `git log -1` 为准
- 工具链：Rust 1.97.1（x86_64-pc-windows-gnu）；PostgreSQL 17.10 隔离实例（端口 55523）
- 测试：`cargo test --workspace` **14 passed / 0 failed**；新增 3 条纯逻辑测试（≤4 预算），既有 11 条全 PASS
- 门禁：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace` 全部 exit 0（`CARGO_TARGET_DIR=../code/target`）
- 隔离 smoke：空库初始化 `admin`；super_admin 列表/创建/PATCH/重置密码/改自己密码命中预期 201/200/204 与 400/401/403/404/409；列表隐藏内置 admin，无 `password_hash` 泄漏；会话撤销与通知行为符合 AC-004/AC-005
- 迁移：未新增、未修改（`backend/migrations` 仍 `0001~0003`）；无 Redis、无新依赖
- 未验证/风险：QA TC-001~TC-006 待执行（含普通 admin 403、keyword、审计 SQL 明细、密码哈希前缀）；真实库 `model-ferry` 未读写；远程 CI 未执行；本机 fresh worktree `target/` 的 `gcc -E` 环境异常仍复用 `code/target`
