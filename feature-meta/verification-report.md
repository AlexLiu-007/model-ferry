# REQ-013 验证报告（Dev 自验 / Handoff）

## 结论

REQ-013 超级管理员自动初始化与禁止注册已实现，AC-001~AC-005 的实现面完成。Rust 门禁全部 exit 0，`cargo test --workspace` 11 passed / 0 failed；隔离 PostgreSQL 空库首次 serve 自动创建 `admin/super_admin`，默认密码登录、JWT 与 `/me` 角色、重启幂等、`migrate` 不初始化、配置覆盖、旧变量忽略、非法配置 fail-fast、register 404 均实测符合契约。未新增/修改迁移。QA Pre-merge TC-001~006 与真实库初始化仍待执行。

## 环境

- 分支：`feature/REQ-013`；基线 `develop @ f08c516`，BA 分配提交 `2ca7834`
- 工作目录：`E:\Work\Anchnet_Project\Rust\model-ferry\feature-REQ-013`
- 工具链：rustc 1.97.1（x86_64-pc-windows-gnu）、cargo 1.97.1；Windows
- PostgreSQL：17.10，`127.0.0.1:5432`，仅使用临时库；真实库 `model-ferry` **未读写**
- 后端二进制：`code/target/debug/mf-admin.exe`（与 feature 源码同时构建，cargo 判定 fresh）
- 门禁构建目标：复用 `code/target`（`CARGO_TARGET_DIR=../code/target`）；原因见“构建环境说明”

## 提交与改动范围

| 提交 | 内容 |
|------|------|
| `78b2148` | `[Dev] 实现超级管理员自动初始化与禁止注册 (关联: REQ-013)`：12 files，+229 −139；config/auth/route/bootstrap/tests/docs |
| 本文件所在提交 | `[Dev] 记录 REQ-013 追溯矩阵与自验报告 (关联: REQ-013)`：feature-meta |

相对 `develop @ f08c516`：修改 `backend/src/{api/routes/admin/auth.rs,bootstrap/mod.rs,modules/auth/*}`、`backend/tests/http.rs`、`crates/mf-config/src/lib.rs`、`.env.example`、`README.md`、`frontend/README.md`、`CHANGELOG.md`；**无迁移改动、无新迁移**，`git diff develop -- backend/migrations` 为空。

## 快速门禁（实际执行）

| 命令 | exit | 结果 |
|------|------|------|
| `cargo fmt --all --check` | 0 | 无格式差异 |
| `CARGO_TARGET_DIR=../code/target cargo clippy --workspace --all-targets -- -D warnings` | 0 | 0 warning |
| `CARGO_TARGET_DIR=../code/target cargo build --workspace` | 0 | fresh |
| `CARGO_TARGET_DIR=../code/target cargo test --workspace` | 0 | **11 passed / 0 failed**（12 suites，3.99s） |
| `git diff --check` | 0 | 无空白错误 |

测试分布：`mf_admin` lib 3、`http` 3、`shutdown` 1、`mf-config` 2、`mf-store` 2；gateway/mf-obs/doc-tests 0。

### 构建环境说明

首次使用 worktree 默认 `target/` 构建时，`ring v0.17.14` 的 build script 因本机 `gcc.exe -E` 返回 1 而失败（`gcc --version` 正常，`gcc -E` 对任意 C 文件 exit 1，stderr 为空）。这是宿主工具链异常，不是源码或依赖问题。验证改用 `code/target` 中已有的 `ring` 产物，其余依赖与 feature 源码均通过 cargo 指纹校验；未修改 `Cargo.toml`/`Cargo.lock`、未调整构建配置。CI（Linux）不受此 Windows 环境问题影响。

## 自动化测试（新增 2 条，预算 ≤2）

1. `crates/mf-config/src/lib.rs::tests::initial_admin_configuration_defaults_overrides_and_rejects_invalid_values`
   - 默认值：`admin` / `admin@model-ferry.local` / `model_ferry@123`；`Config`/`InitialAdmin` Debug 不出现密码。
   - 全量覆盖：用户名 trim、邮箱原样保留大小写、密码覆盖；部分覆盖仅用户名时其余保持默认。
   - 非法值 fail-fast 且错误含变量名：空白用户名、>64 用户名、非法邮箱、含空格邮箱、<8 密码。
   - 旧 `ADMIN_SEED_USERNAME/EMAIL/PASSWORD` 设置后仍使用新默认值，证明不再读取。
2. `backend/tests/http.rs::admin_self_registration_routes_return_not_found_envelope`
   - `POST /api/admin/v1/auth/register` 与 `/signup` 均 404，错误包 `not_found`，响应头与错误体 request_id 一致。

更新测试：`initial_admin_decision_and_error_mapping`（空表 → `Create`，非空 → `SkipExisting`）；`jwt_configuration_is_validated` 移除旧 seed 断言。

## 隔离库 smoke（PASS）

临时库新建后验证，结束已 DROP；未连接真实库。服务 `127.0.0.1:18091/18092`，使用默认 `serve`（无参数）。

### 默认初始化与登录

```text
admin_users: admin|super_admin|active|admin@model-ferry.local|超级管理员|$argon2id$
audit: admin_seeded|auto_init
log: migrations applied
log: WARN initial super administrator created; change the default password promptly username=admin
log: mf-admin listening addr=127.0.0.1:18091 env=dev
login: {"token_type":"Bearer","expires_in":28800,"user":{"username":"admin","role":"super_admin","email":"admin@model-ferry.local","display_name":"超级管理员"}}
jwt_claims: {"sub":"<uuid>","jti":"<uuid>","role":"super_admin","iss":"model-ferry"}
me: {"username":"admin","role":"super_admin","status":"active","email":"admin@model-ferry.local","display_name":"超级管理员"}
restart: admin_users=1, admin_seeded=1
migrate-only: exit 0, admin_users=0
invalid ADMIN_INITIAL_EMAIL: exit 1, 错误含 ADMIN_INITIAL_EMAIL
```

### 覆盖与旧变量

```text
override row: ops_admin|super_admin|Ops.Admin@Example.COM
custom login: {"username":"ops_admin","role":"super_admin","email":"Ops.Admin@Example.COM"}
legacy login (ADMIN_SEED_*): HTTP 401
register: HTTP 404, error.code=not_found
frontend/apps/admin/src 搜索“注册/register/signup”: none
```

日志与响应未出现明文密码、JWT 密钥或完整 token；审计 detail 仅含 `source/username/email`。

## 实现要点

- 配置：移除 `admin_seed_*` 字段与三变量联动校验，新增 `InitialAdmin`（`SecretString` 密码 + 自定义 Debug 脱敏）；`ADMIN_INITIAL_*` 未设置或空串使用内置默认值，用户名 trim 后 1~64、邮箱匹配 `^\S+@\S+$`、密码 ≥8，非法时启动前 fail-fast。
- 初始化：`run_serve` 在迁移完成后调用 `initialize_super_admin`；先查空表，Argon2id 在 blocking 线程运行时哈希，再在事务内 `pg_advisory_xact_lock` + 空表复查后插入，角色 `super_admin`、显示名 `超级管理员`、状态 `active`，同事务写 `admin_seeded`（`source=auto_init`）。`run_migrate` 不调用。
- 角色：JWT claims 与登录/`/me` 响应沿用 DB role；`AuthenticatedAdmin::is_super_admin()` 与路由层 `AdminAuth::is_super_admin()` 已提供，供 REQ-014 使用。
- 禁止注册：admin 认证 router 仅 `login/logout/me`；示例 APP 无注册入口；README 与 ADR-001 明确仅超级管理员可添加管理员。

## 未验证 / 风险 / QA 待办

- QA Pre-merge 需按 `test-cases.md` 执行 TC-001~006，重点：并发首次启动唯一性、真实登录/错误密码、覆盖与非法配置、register 404、门禁与迁移零改动。
- 真实库 `model-ferry` 当前仍无管理员；是否在 Post-merge 对其执行一次 serve 初始化由 BA/用户决定（本 Dev 未写入真实库）。
- 并发多副本只有 advisory lock + 空表复查的代码保证，未做双进程同时启动实测；建议 QA TC-001 覆盖。
- 本机 fresh `feature-REQ-013/target` 构建受 `gcc -E` 异常影响，QA 复验建议复用 `code/target` 或在 CI Linux 执行；这是环境问题，未提交任何变通配置。
- 默认密码 `model_ferry@123` 为公开初始凭据，部署后必须立即修改；启动日志已提示且不输出密码/哈希。
- 前端仅文档更新，无 UI 代码改动，无需浏览器验证；登录页无注册入口已静态核对。
