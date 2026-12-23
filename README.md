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

`.github/workflows/ci.yml` 执行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`。
