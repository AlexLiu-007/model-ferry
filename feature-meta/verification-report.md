# REQ-004 验证报告（Dev 自验 / Handoff）

## 环境

- 分支：`feature/REQ-004`；基线 `develop @ 79493ef`，BA 分配提交 `e1d6a12`
- 实现提交：`51d3680`（feature-meta/报告/状态由本文件所在提交记录，最终 HEAD 以 `git log -1` 为准）
- 工具链：rustc/cargo 1.97.1；构建前 `PATH` 前置 `D:\ProgramData\msys64\mingw64\bin`
- 隔离 PostgreSQL：17.10（`D:\ProgramData\pgsql\bin`），数据目录 `.aw/tmp/REQ-004/dev-pg/data`，端口 **55484**（避开 5432/55482），本地 trust 认证；验证后已停止并删除数据目录
- 服务端口：主服务 `127.0.0.1:18086`，TTL=1 服务 `127.0.0.1:18087`
- 真实库 `model-ferry`：**未连接、未读写**，未使用 `.aw/local/dev.env`，未在真实库创建任何种子/管理员/审计记录
- 无 Docker/sccache/cargo-sweep，相关项未启用（见未验证项）

## 提交与改动范围

| 提交 | 内容 | 主要文件 |
|------|------|----------|
| `51d3680` | 配置、种子、认证模块、admin 路由、错误包、测试辅助、文档与依赖 | `crates/mf-config/src/lib.rs`；`backend/src/modules/auth/*`；`backend/src/api/routes/admin/{mod,auth}.rs`；`backend/src/api/error.rs`；`backend/src/bootstrap/mod.rs`；`backend/tests/{http,shutdown}.rs`；`.env.example`、`README.md`、`CHANGELOG.md`、`Cargo.toml`、`backend/Cargo.toml`、`Cargo.lock` |
| feature-meta 记录提交 | 本报告、追溯矩阵、状态 | `feature-meta/{traceability,verification-report,status}.md` |

### 新增依赖（均为任务卡建议范围）

- `argon2 0.5.3`（features `std`，启用默认 Argon2id/PHC/随机盐）
- `jsonwebtoken 9.3.1`（HS256/Validation）
- `chrono 0.4.46`（serde，时间与会话过期）
- `backend/Cargo.toml` 直接依赖既有 workspace 的 `sqlx`、`thiserror`；`uuid` 增加既有 crate 的 `serde` feature（序列化响应 id）
- Cargo.lock 已同步锁定；无 Redis、无新迁移、未修改 `0001~0003`

### 功能实现要点

- `mf-config`：`JWT_SECRET` 必填且 ≥32 字符；`JWT_TTL_SECONDS` 默认 28800、必须 >0；`ADMIN_SEED_USERNAME/EMAIL/PASSWORD` 全有或全无、seed 密码 ≥8；`SecretString`/`AdminSeed` Debug 脱敏；错误信息含变量名。ALL 配置加载均 fail-fast。
- `modules/auth`：`password.rs` Argon2id PHC hash/verify；`token.rs` HS256 JWT（`sub`/`jti`/`role`/`iat`/`exp`/`iss=model-ferry`，Validation 显式 HS256、leeway 0、required claims）；`repository.rs` 全部 SQL 通过传入的 `writer()` primary；`service.rs` 登录（用户名精确/邮箱大小写不敏感、未知账号 dummy Argon2、统一 401、禁用 403、session+success 审计事务、失败审计）、Bearer 鉴权（签名 + 会话 jti/未撤销/未过期 + 用户 active）、登出撤销当前会话 + 审计、seed 幂等；`dto.rs`/`error.rs` 响应与错误映射。
- `api/routes/admin/auth.rs`：`POST /login`、`GET /me`、`POST /logout`（204），`AdminAuth` Bearer extractor 复用；挂载 `/api/admin/v1/auth`；未改 portal/gateway。
- `bootstrap/mod.rs`：`serve` 在迁移步骤后调用 seed；`migrate` 不执行 seed。
- 安全：登录请求 DTO 不实现 Debug、日志不打印 body/token；审计 detail 仅 identifier/reason/username/email 等；错误响应固定文案 + request_id，不泄露 SQL/堆栈；密码校验/哈希用 `spawn_blocking`，未知账号做 dummy Argon2 校验。

## 快速门禁（feature-REQ-004 根目录）

| 命令 | exit | 结果 |
|------|------|------|
| `cargo fmt --check` | 0 | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | PASS，0 warning/error |
| `cargo build --workspace` | 0 | PASS |
| `cargo test --workspace` | 0 | **9 passed / 0 failed**（新增 4 + 既有 5） |
| `git diff --check` | 0 | PASS |

新增自动化测试 **4** 条（上限 4）：

1. `crates/mf-config/src/lib.rs::tests::jwt_and_seed_configuration_is_validated`：secret 缺失/31 字符、默认 TTL、TTL=0、部分 seed、短 seed 密码、完整 seed、Debug 脱敏。
2. `backend/src/modules/auth/password.rs::tests::argon2id_hashes_and_verifies_passwords`：Argon2id PHC 前缀、非明文、正确/错误密码、dummy hash 有效。
3. `backend/src/modules/auth/token.rs::tests::jwt_round_trip_rejects_expired_and_tampered_tokens`：三段 JWT/claims/iss/ttl、签发校验、篡改签名、错密钥、过期。
4. `backend/src/modules/auth/error.rs::tests::seed_decision_and_error_mapping`：seed 决策四种组合、五类业务错误映射。

既有 5 条：`mf-store` 2、`backend/tests/http.rs` 2、`backend/tests/shutdown.rs` 1；测试辅助已注入测试用 `JWT_SECRET`，默认不依赖真实 DB。门禁日志：`.aw/tmp/REQ-004/dev-logs/{fmt,clippy,build,test,diff-check,test-list}.log`。

## 隔离 PostgreSQL e2e（全部 PASS）

脚本：`.aw/tmp/REQ-004/e2e.ps1`（临时、未入库）；完整证据：`.aw/tmp/REQ-004/dev-logs/e2e-evidence.txt`。

### AC-001 / TC-001、TC-002：配置与种子

- 缺 `JWT_SECRET`：exit 1，输出含 `JWT_SECRET`；31 字符 secret：exit 1，含 `JWT_SECRET`；`JWT_TTL_SECONDS=0`：exit 1，含 `JWT_TTL_SECONDS`；仅配置两个 seed 变量：exit 1，输出同时包含三个 `ADMIN_SEED_*` 变量名。日志：`config-{jwt-missing,jwt-short,ttl-zero,seed-partial}.log`。
- `mf-admin migrate`（带完整 seed 变量）：exit 0；`_sqlx_migrations=1:true,2:true,3:true`；`admin_users=0`、`admin_seeded=0`，证明 migrate 不 seed。
- 首次 `serve`（空库 + 完整 seed）：`admin_users=1|admin|Admin@Example.com|admin|active|$argon2id$|false|true`（role=admin、status=active、email 原样大小写、密码非明文且 Argon2id PHC）；`admin_seeded=1`，detail=`{"email": "Admin@Example.com", "username": "admin"}`；`/livez`、`/readyz` 200。
- 同库再次 serve：`admin_users=1`、`admin_seeded=1`，日志 `admin seed skipped: admin_users already contains a user`；改 `ADMIN_SEED_EMAIL=Other@Example.com` 再启动仍为 `1|Admin@Example.com`，未覆盖原账号。
- 未配置 seed 的空库：`admin_users=0`、`audit_logs=0`，日志 `admin seed skipped: ADMIN_SEED_* is not configured`。

### AC-002 / TC-003、TC-004：登录、会话与审计

- 用户名 + 正确密码：200；`access_token` 为三段 JWT；`token_type=Bearer`；`expires_in=28800`；`user` 含 id/username/email/display_name/role，email=`Admin@Example.com`。
- 邮箱大小写变体 `aDmIn@ExAmPlE.CoM` + 正确密码：200，响应 email 原样为 `Admin@Example.com`；两次 jti 不同。
- JWT claims：`iss=model-ferry`、`role=admin`、`sub/jti` 均为 UUID、`exp-iat=28800`。
- 数据库会话：`2|2|2|28799|28800`（2 行、jti 唯一、均未撤销、`expires_at≈now+28800s`）；两条 `token_jti` 与 claims `jti` 一一对应。
- `login_success` 审计 2 条：`request_id=req-login-user,req-login-email`，detail 不含密码。
- 错误密码：401 `invalid_credentials`；未知账号：401 `invalid_credentials`，code/message 完全一致。
- 禁用账号（正确密码）：403 `account_disabled`，测试后已恢复 active。
- `{}`、缺 `password`、空 identifier/password、非法 JSON：均 400 `invalid_request`，统一错误包 request_id 与响应头一致。
- `login_failed` 审计 3 条，reasons=`bad_password,disabled,unknown_account`，detail 均含 identifier，不含测试密码/错误密码。

### AC-003 / TC-005：`/me` 与 Bearer 鉴权

- 有效 token `GET /me`：200，返回 username/email（原样）/role/status/created_at；request_id 回显。
- 无 Authorization、伪造签名、`Bearer nonsense`：均 401 `unauthorized` 统一错误包，request_id 回显。
- 账号改为 disabled 后既有 token `/me`：401 `unauthorized`，恢复 active。
- `JWT_TTL_SECONDS=1` 登录（expires_in=1），等待 2 秒后 `/me`：401 `unauthorized`（JWT exp 与 DB session 过期双重校验）。

### AC-004 / TC-006：登出与多会话

- A login 两次得到 A/B；A logout：**204**；A 的 `revoked_at` 非空。
- A 撤销后 `/me` 401 `unauthorized`；重复 logout 401。
- A 登出后 B `/me` 200（另一会话不受影响）；B logout 204 后 B `/me` 401。
- `logout` 审计 2 条：actor_id 非空，request_id=`req-logout-a-post,req-logout-b-post`，无 token/密码。

### AC-005 / TC-007：安全与脱敏

- `password_hash`：`$argon2id$` PHC、不等于明文、不含明文。
- `audit_logs.detail`：无 password/access_token/token 字段，无测试密码/错误密码/JWT secret 值（均 0 行）。
- e2e 阶段扫描服务 stdout/stderr 等 **19** 个日志文件，按测试密码、JWT secret、三个完整 token grep：**0 命中**；收尾门禁日志生成后复扫 **22** 个 `.out/.err/.log` 文件，按测试密码、错误密码、JWT secret、JWT 或 `access_token` 特征检查：**0 命中**（`security-grep.txt`）。
- 错误响应无 postgres/panic/stack/SQL/密钥/密码；错误与成功响应均回显 `x-request-id`，错误 body `request_id` 与响应头一致。

### 端到端清理

- 主服务、TTL 服务、所有 seed 启动进程均已停止；隔离 PostgreSQL 已 `pg_ctl stop -m fast`；`.aw/tmp/REQ-004/dev-pg` 已删除。
- 验证后检查：`mf-admin` 进程 0、`postgres` 进程 0、端口 55484/18086/18087 无监听、`dev-pg` 不存在。
- 保留证据日志：`.aw/tmp/REQ-004/dev-logs/`（含 `e2e-evidence.txt`、`security-grep.txt`、各服务日志、门禁日志）。

## 静态核对 / 文档

- `git diff 79493ef..HEAD -- backend/migrations` 输出为空；`backend/migrations` 仍仅 0001/0002/0003 三个文件；未新增迁移。
- `backend/src/api/routes/{portal,gateway}` 相对基线无 diff；`/livez`、`/readyz` 健康检查保持原行为；现有 http/shutdown 测试 PASS。
- 路由仅新增 `/api/admin/v1/auth/{login,logout,me}`，`admin::router` 通过 `/auth` 挂载。
- `.env.example` 增加 `JWT_SECRET`（占位）、`JWT_TTL_SECONDS=28800`、`ADMIN_SEED_USERNAME/EMAIL/PASSWORD`（空占位）；README 环境变量表、认证 API、种子管理员、错误码、登出 204 约定已同步；CHANGELOG Unreleased 已记录。
- 新增依赖仅 argon2/jsonwebtoken/chrono 及既有 workspace 直接依赖/feature；无 Redis、无其他越界依赖。
- 新增代码无解释性注释/TODO/FIXME/调试输出；`cargo fmt`/clippy 全绿。

## 偏离 / 需要知晓点

1. `JWT_SECRET` 为全局配置，`migrate` 子命令也要求提供（任务卡/需求配置为必填；QA TC-002 已按此设置），但 `migrate` 不执行 seed。
2. 登出成功响应固定为 **204 No Content**（README 已明确），符合 acceptance 的 200/204 之一。
3. `ADMIN_SEED_PASSWORD` 在配置层增加最低 8 字符校验（需求明确密码最小 8 位），以 `ADMIN_SEED_PASSWORD` 变量名提示。
4. 登录失败审计对未知账号/错误密码/禁用账号写 `login_failed`；disabled 的 `actor_id` 为 NULL（未认证），`target_id` 记录已知账号 id，detail 只含 identifier/reason。
5. 未知账号执行已验证有效的 dummy Argon2 PHC 校验，降低账号枚举时序差异；非 acceptance 强制项。

## 未验证项 / 风险

1. **真实库 `model-ferry` 未验证**：Dev 未连接/未写入真实库；所有 DB 行为仅在隔离 PG 17.10 验证。QA 应在自己的隔离库（按 TC-001~TC-007）复验，避免生产/真实库管理员数据污染。
2. **远程 Linux CI、Docker 未执行**：本机无 Docker；GitHub Actions 待推送后验证。Windows GNU 下 fmt/clippy/build/test 已全绿。
3. **sccache / cargo-sweep 未启用**：环境无该工具，未运行 sweep；不影响本次功能与门禁结论。
4. **并发/压力测试未做**：登录/登出顺序路径已覆盖；seed 使用事务 advisory lock + 空表复查防多副本竞态，但未做多进程并发 seed 压力测试。登录失败限速/锁定按 D5 不在本 REQ。
5. **审计失败策略**：登录成功的 session+审计在同一事务，审计失败会回滚登录；登录失败审计为 best-effort（写失败只记录脱敏错误日志，仍返回统一认证失败），故障注入未测。
6. **未覆盖范围**：刷新令牌、记住我、找回密码、OAuth/SSO、MFA、登录限速均不在本 REQ。
7. **时间敏感用例**：TTL=1 等待 2 秒的 e2e 已 PASS；若 CI 时钟漂移异常，QA 可复用/直接构造过期 JWT 单测覆盖。

## Handoff

- 状态：**开发完成（待 QA Pre-merge）**；未 push、未 merge、未改 BA 文档或 BA 状态、未触碰其他 worktree、未运行 msg/watch/claim。
- 分支：`feature/REQ-004`；实现提交 `51d3680`，最终 HEAD 以 `git log -1` 为准。
- 必读入口：`backend/src/modules/auth/{service,repository,password,token,dto,error}.rs`、`backend/src/api/routes/admin/auth.rs`、`crates/mf-config/src/lib.rs`、`backend/src/bootstrap/mod.rs`、`README.md`「管理员认证 API」、`.env.example`、`CHANGELOG.md`。
- 建议 QA 复核：TC-001（配置 fail-fast）、TC-002（seed 创建/幂等/跳过/改 seed/migrate 不 seed/Argon2 PHC）、TC-003（用户名与邮箱变体登录/session/JWT/审计）、TC-004（401 统一/403/400/失败审计）、TC-005（me/缺失/伪造/过期/撤销/禁用）、TC-006（logout 204/撤销/重复 401/另一会话/审计）、TC-007（日志/审计/响应 grep）、TC-008（门禁/迁移/接口面/文档）。
- 快速门禁：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`、`git diff --check` 全 exit 0。
- 环境清理：无残留 `mf-admin`/临时 PostgreSQL；`dev-pg` 已删除，日志保留在 `.aw/tmp/REQ-004/dev-logs/`。
