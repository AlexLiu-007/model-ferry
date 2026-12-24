# ModelFerry（模渡）

模型代理中转站：把每一次推理，渡给合适的模型。

## 仓库结构

```text
backend/           mf-admin 控制面服务（bin mf-admin）与内嵌迁移
backend/README.md  后端目录结构、三个接口面与业务模块约定
crates/mf-config/  env 配置解析与凭据脱敏
crates/mf-store/   PostgreSQL 读写分离连接池与迁移执行
crates/mf-obs/     日志初始化与连接串脱敏
gateway/           Phase 3 数据面占位 bin
```

## 本地启动

前置：Rust stable 工具链、PostgreSQL。

```bash
cp .env.example .env
cargo build --workspace
cargo run -p mf-admin
```

服务默认监听 `0.0.0.0:8080`。`DB_AUTO_MIGRATE` 默认为 `true`，启动时自动执行内嵌迁移（多副本通过 PostgreSQL session advisory lock 串行化）。

## 环境变量

| 变量 | 必填 | 默认值 | 说明 |
|------|------|--------|------|
| `APP_ENV` | 否 | `dev` | 运行环境标识 |
| `HTTP_ADDR` | 否 | `0.0.0.0:8080` | 监听地址 |
| `LOG_LEVEL` | 否 | `info` | tracing EnvFilter 指令 |
| `DB_PRIMARY_URL` | 是 | - | primary 数据库连接串；缺失时启动失败 |
| `DB_REPLICA_URL` | 否 | - | replica 连接串；缺省时 reader 回退 primary 并输出 warning |
| `DB_AUTO_MIGRATE` | 否 | `true` | 启动时是否自动迁移 |
| `DB_MAX_CONNS` | 否 | sqlx 默认 | 每个连接池最大连接数 |
| `SHUTDOWN_TIMEOUT_SECS` | 否 | `25` | 收到停机信号后等待在途请求排空的秒数 |

`.env` 可由 dotenvy 从进程工作目录加载，勿提交真实凭据。`.dockerignore` 已排除 `.env` 与 `.env.*`（仅保留 `.env.example` 占位模板），本地凭据不会进入 Docker 构建上下文。

## 迁移

```bash
cargo run -p mf-admin -- migrate
```

`migrate` 子命令执行迁移后退出，不启动 HTTP。设置 `DB_AUTO_MIGRATE=false` 可关闭启动自动迁移。

### 构建与嵌入迁移

`sqlx::migrate!` 在编译期把 `backend/migrations/*.sql` 嵌入 `mf-store`。`crates/mf-store/build.rs` 对迁移目录输出 `cargo:rerun-if-changed`，新增、修改或删除迁移文件后，普通 `cargo build -p mf-admin`（或 `cargo run -p mf-admin`）会自动重新编译 `mf-store` 与 `mf-admin`，不需要改动 Rust 源码。

若怀疑构建缓存异常（例如迁移文件已变化，但新二进制没有对应版本），执行 `cargo clean -p mf-store` 后重新 `cargo build -p mf-admin`，强制重编译嵌入迁移的 crate。

### 迁移后版本一致性校验

`mf-admin migrate` 与启动时的自动迁移（`DB_AUTO_MIGRATE=true`）在迁移执行完成后会查询 `_sqlx_migrations` 的 `version`、`success`，并与二进制内嵌的迁移版本比对：

- 二进制内嵌的每个版本都必须已应用且 `success=true`；
- 数据库中存在二进制不认识的已应用版本（通常是新二进制已迁移、旧二进制仍在运行）视为二进制过旧；
- 内嵌版本在数据库中缺失或记录为失败同样视为不一致。

校验通过时日志输出已应用版本列表（`migration versions verified`，`applied=[...]`）。校验不一致时 `migrate` 以非 0 退出；启动路径直接失败退出，不会开始监听。错误信息包含内嵌版本、已应用版本列表及具体问题（如未知版本号）。部署新迁移时先更新二进制，多副本使用包含同一批迁移的二进制。

### 行尾统一 LF 与迁移 checksum

`sqlx` 按迁移文件字节计算 SHA-384 checksum。仓库根 `.gitattributes` 统一文本文件（`*.sql`、`*.rs`、`*.toml`、`*.md`、`*.yml`、`*.yaml`、`*.json`、`*.sh` 与 `Dockerfile`）为 LF；Windows 上即使 `core.autocrlf=true`，checkout 后迁移文件仍是 LF 字节，与 Linux 一致，同一数据库可在不同平台间共享 checksum。

- 不要用 CRLF 保存或改写迁移文件，编辑器与格式化工具应保留 LF。
- 核对：`git ls-files --eol -- backend/migrations` 应显示 `i/lf w/lf attr/text eol=lf`。
- CI 的 Linux job 会检查 `backend/migrations/*.sql` 不含 CRLF，发现即失败。

### 本地开发库 checksum 基线重建（仅空库，需先备份）

行尾修复前在 Windows 上迁移过的本地开发库，`_sqlx_migrations` 记录的是 CRLF 字节的 checksum，与 LF 二进制不一致时会被判定为迁移被修改。仅当三张业务表均为空时可按下述流程重建基线；应用代码不会自动执行任何清空操作，真实库由维护者手工执行：

1. 确认三张业务表均为 0 行（任一非 0 立即停止）：

   ```sql
   SELECT (SELECT count(*) FROM admin_users) AS users,
          (SELECT count(*) FROM admin_sessions) AS sessions,
          (SELECT count(*) FROM audit_logs) AS audits;
   ```

2. 备份整个库（连接参数按本机实际环境调整）：

   ```bash
   pg_dump -Fc -h 127.0.0.1 -p 5432 -U postgres -d model-ferry -f model-ferry-backup.dump
   ```

3. 清空三张业务表与迁移记录表：

   ```sql
   DROP TABLE audit_logs, admin_sessions, admin_users, _sqlx_migrations CASCADE;
   ```

4. 在 LF 工作区重建二进制：`cargo clean -p mf-store`，然后 `cargo build -p mf-admin`。
5. 重新应用迁移：`mf-admin migrate`（或让服务以 `DB_AUTO_MIGRATE=true` 启动自动迁移）。
6. 验证：`_sqlx_migrations` 中 version 1/2/3 均 `success=true`，每条 `checksum` 与本机 LF 迁移文件的 SHA-384 一致；表注释 3/3、列注释 24/24（含 `admin_users.email` 中文注释）；启动服务后 `GET /readyz` 返回 200。任一步失败用备份恢复：`pg_restore --clean --if-exists -h 127.0.0.1 -p 5432 -U postgres -d model-ferry model-ferry-backup.dump`。

## 健康检查

- `GET /livez`：进程存活，不访问数据库。
- `GET /readyz`：检查 primary 与已配置的 replica（2s 超时），全部可用返回 200，否则返回 503 统一错误包。

```bash
curl -i http://127.0.0.1:8080/livez
curl -i http://127.0.0.1:8080/readyz
```

## 错误与请求 ID

所有错误返回 `{"error":{"code","message","request_id"}}`，未知路由返回 404、错误方法返回 405。请求携带合法的 `x-request-id` 时原样回显，否则生成 UUID；响应头、错误体与日志使用同一 ID。

## 优雅停机

正常服务阶段不设超时。只有收到 Ctrl+C 或 SIGTERM 后才停止接受新连接并开始 drain 计时，等待在途请求结束；超过 `SHUTDOWN_TIMEOUT_SECS`（默认 25s）则强制结束，退出码 0。未收到信号时服务持续运行。

## CI

`.github/workflows/ci.yml` 在 Linux 上先检查 `backend/migrations/*.sql` 的行尾（含 CRLF 即失败），再执行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`。
