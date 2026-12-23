# REQ-001 追溯性矩阵

| AC | 代码位置 | 自动化测试 | 手工/异步验证 | 状态 |
|----|----------|------------|---------------|------|
| AC-001 工作区构建、格式与 Lint 全绿 | `Cargo.toml`（members: gateway/backend/mf-config/mf-store/mf-obs）、各 crate `Cargo.toml`、`backend/src/*`、`gateway/src/main.rs` | `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`（本机均退出 0） | 静态扫描无 TODO/FIXME/解释性注释；无 `.env` 入库；`cargo metadata` 核对成员 | 已验证（本地快速门禁） |
| AC-002 启动自动迁移且多副本安全 | `crates/mf-store/src/lib.rs`（`MIGRATION_LOCK_KEY`、`run_migrations` 使用 `pg_advisory_lock` + `sqlx::migrate!`）、`backend/migrations/0001_admin_foundation.sql`、`backend/src/main.rs` | 无新增 Rust 测试（按测试预算由脚本覆盖） | 临时 PG 17：`mf-admin migrate` 首次退出 0 建 3 表 + `_sqlx_migrations` 1 行；重复执行退出 0 且迁移仍 1 行；并发两个 `mf-admin migrate` 均退出 0，迁移记录 1 行；默认启动自动迁移成功 | 已验证（本地临时 PG）；确定性持锁阻塞/失败路径释放锁待 QA 异步验证 |
| AC-003 PostgreSQL 读写分离连接池 | `crates/mf-store/src/lib.rs`（`DbPools::connect/writer/reader/health_check`）、`crates/mf-config/src/lib.rs` | `crates/mf-store/src/lib.rs::tests::writer_and_reader_targets`（writer→primary、reader→replica、无 replica 回退 primary） | 临时 PG 双库：`/readyz` 对 primary+replica 返回 200；replica 指向不可用端口返回 503（实测 2020ms）；未配置 replica 启动日志含回退 warning；业务层未直接使用裸 `PgPool::connect` | 已验证；双库 `select current_database()` SQL 级验证与日志断言细节待 QA |
| AC-004 健康检查、错误包与请求 ID | `backend/src/routes.rs`（`/livez`、`/readyz`）、`backend/src/error.rs`、`backend/src/request_id.rs`、`backend/src/app.rs` | `backend/tests/http.rs::livez_ok_and_readyz_unavailable_without_database`、`error_envelope_and_request_id_propagation`（200 livez、503 readyz≤3s、404/405 错误包、request_id 回显/生成/超长替换、响应头与 body 一致） | 临时 PG 服务实测：`/livez` 200、`/readyz` 200（双库）/503（DB 不可用）、404/405 统一 JSON 与 `x-request-id` 回显、日志含同一 request_id、日志不泄露密码 | 已验证 |
| AC-005 配置、迁移开关、文档与镜像交付物 | `crates/mf-config/src/lib.rs`、`backend/src/main.rs`（`migrate` 子命令、`DB_AUTO_MIGRATE`）、`.env.example`、`README.md`、`backend/Dockerfile`、`.github/workflows/ci.yml` | 无新增 Rust 测试（负向由手工/脚本覆盖） | 无 `.env` 空目录缺失 `DB_PRIMARY_URL`：`mf-admin` 与 `mf-admin migrate` 均退出 1 且 stderr 含变量名；`DB_AUTO_MIGRATE=false` 启动空库无表，`mf-admin migrate` 后建表并退出 0；`.env.example` 7 个变量齐全无真实密钥；README/CI/Dockerfile 静态核对通过 | 已验证（本机无 Docker，`docker build` 标记异步） |
| AC-006 优雅停机 | `backend/src/main.rs`（`shutdown_signal`、`with_graceful_shutdown`、25s 超时退出 0） | 无新增 Rust 测试（跨平台信号脚本） | Windows 控制台 `CTRL_C_EVENT` 辅助脚本：收到信号日志、停止监听、端口拒绝新连接、退出码 0、耗时 275ms；Linux `kill -INT/kill -TERM` 待 CI/QA | 已验证（Windows Ctrl+C 路径）；Linux SIGTERM 待异步验证 |

## 新增自动化测试清单（3 条，符合 ≤3 预算）

1. `crates/mf-store/src/lib.rs::tests::writer_and_reader_targets`
2. `backend/tests/http.rs::livez_ok_and_readyz_unavailable_without_database`
3. `backend/tests/http.rs::error_envelope_and_request_id_propagation`
