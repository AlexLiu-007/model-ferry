# REQ-001 验证报告

## 环境

- 分支：`feature/REQ-001`，基于 `develop`（基线 `7fcf5d8`）
- 工具链：rustc/cargo 1.97.1（本机默认 `stable-x86_64-pc-windows-gnu`）
- 临时 PostgreSQL：17.10，`D:\ProgramData\pgsql\bin`，数据目录 `E:\Work\Anchnet_Project\Rust\model-ferry\.aw\tmp\REQ-001\pg`，端口 55432
- Docker：未安装（Dockerfile 仅静态核对）；pnpm：未安装
- 本地环境注记：本机 `PATH` 中 MSYS2 mingw64 的 DLL 顺序导致 `gcc` 的 `cc1.exe` 报 `STATUS_ENTRYPOINT_NOT_FOUND`，构建时临时将 `D:\ProgramData\msys64\mingw64\bin` 置于 PATH 最前即可正常编译 `ring`；未修改用户系统环境。

## 快速门禁

在 `feature-REQ-001`（code 仓库根）执行：

| 命令 | 结果 |
|------|------|
| `cargo fmt --check` | PASS（exit 0） |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS（exit 0） |
| `cargo build --workspace` | PASS（exit 0） |
| `cargo test --workspace` | PASS：3 条新增测试全绿（mf-store 1、backend 集成 2） |
| `cargo metadata --no-deps` | members 含 `gateway`、`backend`(mf-admin bin)、`mf-config`、`mf-store`、`mf-obs` |
| 静态扫描 | 无 TODO/FIXME/XXX；无解释性注释；无 `.env` 入库 |

## 临时 PG 手工/脚本自检结果

1. `mf-admin migrate`（`mf_primary`）：exit 0；`_sqlx_migrations` success 行数 1；`admin_users`/`admin_sessions`/`audit_logs` 均存在。
2. 重复 `mf-admin migrate`：exit 0；迁移行数仍为 1。
3. 并发两个 `mf-admin migrate`（`mf_concurrent` 空库）：两者 exit 0；`_sqlx_migrations` 总行数 1、distinct version 1。
4. 默认自动迁移启动：`/livez` 200；服务日志 `migrations applied`；`/readyz` 主从配置下 200。
5. `DB_AUTO_MIGRATE=false` + 空库 `mf_switch` 启动：`/livez` 200；`admin_users` 与 `_sqlx_migrations` 均为空；随后 `mf-admin migrate` exit 0 并建表。
6. 缺失 `DB_PRIMARY_URL`（无 `.env` 目录）：`mf-admin` 与 `mf-admin migrate` 均 exit 1，stderr 含 `missing required environment variable: DB_PRIMARY_URL`。
7. replica 不可用（端口 55499）：`/readyz` 返回 503 统一错误包，耗时约 2020ms；`/livez` 仍 200。
8. 未配置 replica：启动日志含 `DB_REPLICA_URL is not configured; reader pool falls back to primary` warning；`/readyz` 200。
9. 密码脱敏：含 `supersecretpw` 的不可用主库 URL 启动并访问 `/readyz`(503)/`/livez`(200)，输出与日志中未出现密码明文。
10. `x-request-id: test-123` 请求 404/405：响应头回显 `test-123`，错误体 `request_id` 一致；未带 ID 时生成 UUID；日志 span 携带同一 `request_id`。
11. 优雅停机（Windows `CTRL_C_EVENT` 辅助脚本）：日志出现 `received shutdown signal; draining connections` 与 `mf-admin stopped`；进程退出码 0、耗时约 275ms；停机后原地址连接被拒绝。

## 偏离与风险

- **目录位置**：任务卡中的 `code/` 前缀在本 worktree 即 code 仓库根（`feature-REQ-001/` 本身是 code worktree，已有 `backend/`、`gateway/`、`frontend/` 占位），因此文件落在 worktree 根（`Cargo.toml`、`backend/`、`crates/`、`.github/workflows/ci.yml` 等），未额外创建 `code/` 子目录，避免与 git/CI 约定冲突。
- **`rust-toolchain.toml` 未保留**：本机 rustup 默认 toolchain 为 `stable-x86_64-pc-windows-gnu`，而 `rust-toolchain.toml` 中 `channel = "stable"` 会按宿主解析到未配置链接器的 `stable-x86_64-pc-windows-msvc` 导致构建失败；删除该文件以使用本机默认 toolchain，CI 中 `dtolnay/rust-toolchain@stable` 显式指定。
- **sccache / cargo-sweep**：本机未预装，已尝试本地安装到 `.local/tools`，结果见下方异步验证状态；安装未完成或未使用不阻塞功能验收。
- **根 `README.md` 复用**：任务卡/Spec 的 `code/README.md` 即本仓库根 `README.md`，在保留项目简介基础上补充启动/环境变量/迁移/健康检查说明。
- **花括号/依赖**：未引入 `tower-http` 与 `chrono` 的直接使用（sqlx 启用 `chrono` feature）；未使用 compile-time `query!` 宏，仅使用 `sqlx::migrate!`。
- **风险**：`/readyz` 使用 sqlx lazy pool + 2s 外层超时，若网络环境连接建立耗时接近 2s 可能略超 2020ms；Dockerfile 与 CI 未在本机实际构建/运行；Linux SIGTERM 分支未在本机执行（受 `cfg(unix)` 保护，CI 验证）。

## 异步验证状态

| 项 | 命令/方式 | 状态 |
|----|-----------|------|
| Dockerfile 构建与容器 `/livez` | `docker build -t mf-admin:req001 -f backend/Dockerfile .`（仓库根） | 未执行（本机无 Docker），待 CI/有 Docker 环境验证 |
| GitHub Actions CI | push/PR 触发 `.github/workflows/ci.yml` | 未执行（本地无远程），待远程 CI |
| Linux SIGTERM 优雅停机 | `kill -TERM <pid>` 后检查退出码 0 与端口拒绝 | 未执行（Windows 本机），待 CI/QA |
| 确定性 advisory lock 阻塞与失败释放锁 | psql 持有 `MIGRATION_LOCK_KEY` 后跑 `mf-admin migrate`；失败后重跑 | 未执行，待 QA 异步集成 |
| sccache / cargo-sweep 本地安装 | `cargo install --locked --root .local/tools sccache cargo-sweep` | 曾尝试，编译超过预算被终止；本地未安装，构建未启用 sccache wrapper，记录为环境缺项（不阻塞验收） |
| 双库 `select current_database()` 连接级验证 | 临时 PG primary/replica 分别查询 | 未写成 Rust 测试（受 ≤3 测试预算限制），由 QA 集成验证 |

## Handoff

- 交付：REQ-001 后端骨架与数据库基础设施，代码已小步提交至 `feature/REQ-001`（未 push/merge，未改 BA/status 同步流程）。
- 快速门禁：fmt/clippy/build/test 全部 PASS；新增自动化测试 3 条（预算内，full 未单独跑，`cargo test --workspace` 即全部测试）。
- 必读入口：`README.md`、`.env.example`、`backend/src/main.rs`、`backend/src/routes.rs`、`backend/src/request_id.rs`、`crates/mf-store/src/lib.rs`、`backend/migrations/0001_admin_foundation.sql`、`backend/tests/http.rs`。
- 待 QA/CI：Docker 构建、Linux SIGTERM、advisory lock 持锁阻塞/失败路径、双库连接级与日志 warning 断言；临时 PG 实例已停止（数据在 `.aw/tmp/REQ-001/pg`，可按 test-cases.md 重新 `pg_ctl start` 复用）。
- sccache/cargo-sweep：尝试本地安装（`.local/tools`）未在时间预算内完成并终止；本机仍无 sccache/cargo-sweep，未在 Cargo 配置中硬编码 `rustc-wrapper`，记录为异步/环境缺项，待 CI 或环境补齐。
