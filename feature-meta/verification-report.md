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

---

## 返工记录（2026-12-23，QA Pre-merge FAIL 退回）

- 退回基线：`feature/REQ-001` @ `faf72c6`
- 本轮提交：
  - `5b1d3c5` `[Dev] 重构后端模块化目录并拆分三接口面 (关联: REQ-001)`
  - `a5026c4` `[Dev] 修复无信号自动退出，停机超时仅在信号后计时 (BUG-001, 关联: REQ-001)`
  - `fc68550` `[Dev] Docker 构建上下文排除 .env 凭据文件 (BUG-002, 关联: REQ-001)`
  - `dc24449` `[Dev] 迁移失败 fatal 错误链只输出一次 (BUG-003, 关联: REQ-001)`
  - 文档更新提交（本报告、traceability、status、CHANGELOG）紧随其后，分支最终 HEAD 以 `git log -1` 为准。
- 未 merge/push，未改 BA，未运行 msg/watch/claim，未新建 worktree；所有临时脚本与日志仅位于 `.aw/tmp/REQ-001/rework/`。

### BUG-001（P0）：无信号自退修复

根因：旧 `main.rs` 将 `tokio::time::timeout(SHUTDOWN_TIMEOUT, axum::serve(...).with_graceful_shutdown(...))` 包住整个 server future，计时从启动开始。

修复（`a5026c4`）：

- `backend/src/bootstrap/server.rs::serve(listener, app, shutdown, shutdown_timeout)`：将 `axum::serve(...).with_graceful_shutdown(...).into_future()` 固定后 `tokio::select!`：
  - 正常服务阶段只等待 server future 或 `shutdown` 完成（`shutdown` 完成后在 graceful future 内记录 `received shutdown signal; draining connections` 并经 `oneshot` 通知），此阶段无任何超时包裹。
  - 仅在收到信号通知后才 `tokio::time::timeout(shutdown_timeout, server.as_mut())`；限时内排空返回 `Ok(())`；超时 warn `graceful shutdown timed out; exiting` 并返回 `Ok(())`（随后 `run_serve` 记录 `mf-admin stopped`，进程 exit 0）。
- `crates/mf-config/src/lib.rs`：新增 `SHUTDOWN_TIMEOUT_SECS`（u64，默认 25，必须 >0；非法值报 `invalid value for environment variable SHUTDOWN_TIMEOUT_SECS: ...`），字段 `Config.shutdown_timeout_secs`。
- 回归测试（本轮唯一新增自动化测试）：`backend/tests/shutdown.rs::shutdown_timeout_starts_only_after_signal`（200ms 超时，无信号等待 600ms 后断言 server task 未结束且真实 HTTP `GET /livez` 返回 200 + `{"status":"ok"}`，再发信号断言 5s 内干净完成）。实测 0.61s PASS；旧实现会在 200ms 自主退出，该断言会失败。
- 真实进程自验（`.aw/tmp/REQ-001/rework/verify-lifecycle.ps1`，日志 `.aw/tmp/REQ-001/rework/logs/lifecycle*`，真实本地 PostgreSQL 17 隔离库 `mf_rework_smoke`，`SHUTDOWN_TIMEOUT_SECS=3`，`HTTP_ADDR=127.0.0.1:18080`）：

```text
migrate_exit=0 tables=_sqlx_migrations,admin_sessions,admin_users,audit_logs successful_migration_rows=1
livez_after_start=True livez_status=200 body={"status":"ok"} readyz_status=200 body={"status":"ok"}
no_signal_wait_seconds=5 configured_shutdown_timeout_seconds=3 alive_after_timeout=True livez_after_timeout=200
ctrl_c_helper_exit=0 process_exited=True exit_code=0 livez_after_exit=connection_refused
log_received_signal=True log_stopped=True log_timed_out=False password_leaked=False
```

- 无信号等待 5s > 配置超时 3s：进程仍存活且 `/livez` 200（旧实现约 3s 会自退）。
- 复用 QA 的 `ctrl-c-helper.ps1` 发 Windows `CTRL_C_EVENT`：helper exit 0，服务在 3s 限时内排空并 exit 0，退出后连接被拒绝，日志无超时告警。
- 隔离库验证完毕已 `DROP DATABASE ... WITH (FORCE)`；无残留 `mf-admin` 进程。

### BUG-002（P2）：.dockerignore 排除本地 env

- 修复（`fc68550`）：`.dockerignore` 追加 `.env`、`.env.*`、`!.env.example`；`README.md` 同步说明本地凭据不会进入 Docker 构建上下文。
- 静态核对：原有 `target/`、`.git/`、`.local/`、`.aw/`、`feature-meta/`、`frontend/` 规则保留；`.env`、`.env.local` 等被排除，`.env.example` 由后置 `!.env.example` 放行；仓库仅跟踪 `.env.example`。
- 本机无 Docker：`docker build` 与真实构建上下文未执行，属环境缺项（与上一轮相同）。

### BUG-003（P3）：顶层 fatal 错误链去重

- 根因：`anyhow` 的 `{:#}` 逐层拼接 source chain，而 `StoreError::Migration` / `MigrateError` / `sqlx::Error` 的 Display 已内嵌下层消息，导致同一段 `database migration failed: ... relation "admin_users" already exists` 重复 4 次。
- 修复（`dc24449`）：`backend/src/bootstrap/mod.rs::report_fatal` + `format_error_chain`：遍历 `error.chain()`，若当前消息已包含在已渲染文本中则跳过，否则以 `: ` 追加；最后整体经 `mf_obs::redact_credentials`。`main.rs` 仅调用 `report_fatal` 后 `exit(1)`。既有 anyhow context（如 `failed to bind ...`、`failed to load .env file`）仍会在未被外层内嵌时追加。
- 真实 PG 复验（`.aw/tmp/REQ-001/rework/verify-bug003.ps1`，隔离库 `mf_rework_bug003` 预建冲突表 `admin_users`，日志 `bug003-migrate.*`）：

```text
migrate_exit=1 database_migration_failed_occurrences=1 relation_error_present=True password_leaked=False stderr_line_count=1
stderr_first_line=fatal: database migration failed: while executing migration 1: error returned from database: relation "admin_users" already exists
```

- 仅 1 行 stderr、同一错误链只出现 1 次、退出码 1、脱敏检查通过；隔离库已删除。

### 模块化目录与三接口面（用户新增要求 9/10、D6）

- `backend/src/` 新结构（旧 `app.rs`/`routes.rs`/`request_id.rs`/`error.rs` 已删除，逻辑迁入对应位置，行为不变）：

```text
backend/src/main.rs                 极薄入口：bootstrap::run → report_fatal + exit 1
backend/src/lib.rs                  pub api/bootstrap/modules/state + re-export build_app/AppState/DbPools
backend/src/state.rs                AppState { db: DbPools, config: Arc<Config> }
backend/src/bootstrap/mod.rs        run/run_serve/run_migrate/report_fatal/format_error_chain
backend/src/bootstrap/cli.rs        serve|migrate 解析
backend/src/bootstrap/server.rs     serve（信号后计时超时）/shutdown_signal
backend/src/api/mod.rs
backend/src/api/error.rs            ApiError → 统一错误包
backend/src/api/middleware/mod.rs
backend/src/api/middleware/request_id.rs
backend/src/api/routes/mod.rs       /livez、/readyz + nest 三面 + fallback/405 + request_id 层
backend/src/api/routes/health.rs
backend/src/api/routes/fallback.rs
backend/src/api/routes/admin/mod.rs     pub fn router() -> Router<AppState>（空）
backend/src/api/routes/portal/mod.rs    pub fn router() -> Router<AppState>（空）
backend/src/api/routes/gateway/mod.rs   pub fn router() -> Router<AppState>（空）
backend/src/modules/mod.rs          模块约定文档（本 REQ 不建业务模块）
backend/README.md                   目录结构、三接口面、模块约定（writer/reader）、停机/健康检查说明
```

- `api/routes/mod.rs` 常量与挂载：`ADMIN_API_PREFIX=/api/admin/v1` → `admin::router()`；`PORTAL_API_PREFIX=/api/portal/v1` → `portal::router()`；`GATEWAY_API_PREFIX=/internal/gateway/v1` → `gateway::router()`；三面目录/routers 独立，无跨面挂载或共用鉴权；`/livez`、`/readyz` 保持根路径。
- 真实进程冒烟（同一 lifecycle 证据）：

```text
surface=/api/admin/v1/ping status=404 code=not_found header_request_id=rework-api-admin-v1-ping body_request_id=rework-api-admin-v1-ping
surface=/api/portal/v1/ping status=404 code=not_found header_request_id=rework-api-portal-v1-ping body_request_id=rework-api-portal-v1-ping
surface=/internal/gateway/v1/ping status=404 code=not_found header_request_id=rework-internal-gateway-v1-ping body_request_id=rework-internal-gateway-v1-ping
```

- 其他适配：`DbPools` 增加 `#[derive(Clone)]`，`fallback_warned` 改为 `Arc<AtomicBool>`（克隆间共享 warning 只提示一次语义）；`mf-config` 增加 `Config::from_lookup` 供 `from_env` 与测试确定性构造配置（不写进程环境变量）；workspace `tokio` 增加 `io-util` feature 供回归测试的真实 TCP 请求；未新增第三方 crate；未引入业务接口、前端或 Redis 依赖。

### 快速门禁（本轮独立复跑，日志 `.aw/tmp/REQ-001/rework/logs/gates/`）

| 命令 | exit | 实测耗时 | 结果 |
|------|------|----------|------|
| `cargo fmt --check` | 0 | 355 ms | 通过，无格式差异 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 2,813 ms | 通过，无 warning |
| `cargo build --workspace` | 0 | 744 ms | 通过（增量） |
| `cargo test --workspace` | 0 | 13,368 ms | **4 passed / 0 failed / 0 ignored** |

- `cargo test` 明细：`backend/tests/http.rs` 2 passed（2.01s）；`backend/tests/shutdown.rs` 1 passed（0.61s）；`mf-store` 单测 1 passed（0.00s）；`gateway`/`mf-config`/`mf-obs`/lib/bin/doc-tests 均 0 tests。
- 测试预算：累计自动化测试 4 条（原 3 条保留并通过 + 本轮新增 1 条 BUG-001 回归），符合「新增至多 1 条/总数至多 4 条」。
- `git diff --check faf72c6..HEAD` exit 0；`backend/src`、`backend/tests`、`crates` 无解释性注释、无 TODO/FIXME/XXX（仅 `modules/mod.rs` 的 `//!` 公开模块文档）；无真实密钥入库。

### 本轮未验证项 / 风险

- **Docker 构建与容器运行**：仍无 Docker，仅静态核对 `.dockerignore`、Dockerfile；`docker build` 与容器内 `/livez` 未验证（不阻塞，异步）。
- **远程 GitHub Actions**：无远程 CI，未触发；工作流未改，本地等价命令全部通过。
- **Linux SIGTERM**：`cfg(unix)` 分支仅代码审查（Windows 构建不编译该分支），未在 Linux 上 `kill -TERM` 实测；Windows Ctrl+C 已实测。
- **超时强制结束分支**：自动化与手工自验覆盖「无信号存活」与「信号后限时内 exit 0」；未构造超过 `SHUTDOWN_TIMEOUT_SECS` 的在途请求来触发 `graceful shutdown timed out; exiting` 后 exit 0 的运行时路径（本 REQ 无慢接口）；该分支代码返回 `Ok(())`，按约定 exit 0，待 QA 如需可用长连接/阻塞端点复验。
- **sccache / cargo-sweep**：本机未安装，未启用（环境缺项，不阻塞）；未 `cargo clean`，复用既有 `target/`。
- **未触碰用户库 `model-ferry`**：所有迁移/失败/停机自验均在本地 PG 实例的隔离临时库（`mf_rework_bug003`、`mf_rework_smoke`）中进行，结束后已强制删除；仅从 `.aw/tmp/REQ-001/local.env` 读取凭据作为子进程环境变量，未写入仓库。
- **风险**：`serve` 依赖 `axum::serve(...).with_graceful_shutdown(...).into_future()` 的 `IntoFuture` 形态（axum 0.8，已编译+实测）；`AppState` 现同时持有 `Arc<Config>`，后续模块可通过 `state.config` 读取配置；`DbPools::clone` 共享同一连接池与 warning 标志，属预期语义。

### Handoff（返工轮）

- 分支：`feature/REQ-001`，返工代码提交 `5b1d3c5` → `a5026c4` → `fc68550` → `dc24449`，文档记录提交紧随其后；分支最终 HEAD 以 `git log -1` 为准。未 push/merge。
- 修复清单：BUG-001（`a5026c4`，P0）、BUG-002（`fc68550`，P2）、BUG-003（`dc24449`，P3）；模块化目录 + 三接口面 + `backend/README.md`（`5b1d3c5`）。BUG 文件未改（仍 open，由 QA 复验/BA 关闭）。
- 快速门禁：fmt/clippy/build/test 全部 PASS，4 条自动化测试全绿；本轮新增 1 条（BUG-001 回归）。
- 建议 QA 复验：① 无信号 > 超时存活、信号后 exit 0（脚本与日志见 `.aw/tmp/REQ-001/rework/`）；② 迁移失败 stderr 单次错误链且脱敏；③ `.dockerignore` 静态/有 Docker 时构建上下文核对；④ 三接口面路径 404 统一错误包及 request_id 回显；⑤ 视需要复跑双库 `/readyz` 与 Linux SIGTERM。
- 必读入口：`backend/README.md`、`backend/src/bootstrap/server.rs`、`backend/src/bootstrap/mod.rs`、`backend/src/api/routes/mod.rs`、`backend/tests/shutdown.rs`、`.dockerignore`、`.env.example`、`README.md`。
