# REQ-013 追溯性矩阵

- 需求：REQ-013 超级管理员自动初始化 + 管理员角色约束
- 分支：`feature/REQ-013`（基线 `develop @ f08c516`，BA 分配提交 `2ca7834`）
- 实现提交：`78b2148`（code/config/tests/docs；本文件所在提交记录 feature-meta，最终 HEAD 以 `git log -1` 为准）
- 新增自动化测试：2 条（预算 ≤2），全部 PASS；既有 seed 测试已按新语义更新
- 验证环境：Rust 1.97.1 / Windows；隔离 PostgreSQL 17.10（复用本地实例，新建临时库后删除）；后端二进制 `code/target/debug/mf-admin.exe`

| AC | 代码位置 | 自动化测试 | 手工/异步验证 | 状态 |
|----|----------|------------|---------------|------|
| AC-001 空库首次 serve 自动创建超级管理员 | `crates/mf-config/src/lib.rs`（默认值与校验）、`backend/src/modules/auth/service.rs`（`initial_admin_decision`、`initialize_super_admin`）、`backend/src/modules/auth/repository.rs`（事务 + advisory lock + 空表复查 + `admin_seeded` 审计）、`backend/src/bootstrap/mod.rs`（仅 serve 调用） | `initial_admin_decision_and_error_mapping`；`initial_admin_configuration_defaults_overrides_and_rejects_invalid_values` | 隔离空库启动：`admin/super_admin/active/admin@model-ferry.local/超级管理员`，`password_hash` 为 `$argon2id$`；审计 `admin_seeded|auto_init`；重启后仍 1 行 1 审计；`migrate` 后 0 行 | 已验证（Dev smoke）；QA TC-001/TC-004 待执行 |
| AC-002 默认超级管理员登录与角色 | `backend/src/modules/auth/service.rs`（登录沿 DB role 签发 JWT）、`backend/src/api/routes/admin/auth.rs`（`AdminAuth::is_super_admin`） | 既有 `jwt_round_trip_rejects_expired_and_tampered_tokens`、`argon2id_hashes_and_verifies_passwords` 回归 | 隔离库 `POST /auth/login`（admin/model_ferry@123）200；JWT claims `role=super_admin`、`iss=model-ferry`；`/auth/me` role/status/email/display_name 正确 | 已验证（Dev smoke）；QA TC-002 待执行 |
| AC-003 配置覆盖与校验 | `crates/mf-config/src/lib.rs`（`ADMIN_INITIAL_*` 默认值/覆盖/fail-fast，`ADMIN_SEED_*` 不再读取）、`.env.example`、`README.md` | `initial_admin_configuration_defaults_overrides_and_rejects_invalid_values` 覆盖默认值、部分覆盖、全量覆盖、空白用户名、超长用户名、非法邮箱、短密码、旧变量忽略、Debug 脱敏 | 全量覆盖启动后行为 `ops_admin/super_admin/Ops.Admin@Example.COM`，自定义密码登录 200；旧 `legacy` 账号登录 401；`ADMIN_INITIAL_EMAIL=bad-email` exit 1 且错误含变量名 | 已验证（单测 + 隔离库 smoke）；QA TC-003/TC-004 待执行 |
| AC-004 禁止自助注册 | `backend/src/api/routes/admin/auth.rs`（只挂 login/logout/me）、`backend/tests/http.rs`、`README.md`、`frontend/README.md` | `admin_self_registration_routes_return_not_found_envelope`：`POST /api/admin/v1/auth/register` 与 `/signup` 均 404、统一错误包、request_id 透传 | 运行中服务 `POST /auth/register` → 404 `not_found`；`frontend/apps/admin/src` 无“注册/register/signup”入口；ADR-001 已写明仅超级管理员可添加管理员 | 已验证；QA TC-005 待执行 |
| AC-005 工程门禁与文档 | `README.md`、`.env.example`、`frontend/README.md`、`CHANGELOG.md`；无迁移改动 | `cargo test --workspace` 11 passed；register/配置/决策测试覆盖本 REQ 新增逻辑 | `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`git diff --check` 全部 exit 0；`git diff develop -- backend/migrations` 为空；日志无明文密码 | 已验证（本地）；QA TC-006 与远程 CI 待执行 |

## 新增/更新自动化测试清单（全部 PASS）

1. 新增 `crates/mf-config/src/lib.rs::tests::initial_admin_configuration_defaults_overrides_and_rejects_invalid_values`：默认值、全量/部分覆盖、旧 `ADMIN_SEED_*` 忽略、非法用户名/邮箱/密码 fail-fast、Debug 不泄露初始密码。
2. 新增 `backend/tests/http.rs::admin_self_registration_routes_return_not_found_envelope`：register/signup 404 统一错误包与 request ID。
3. 更新 `backend/src/modules/auth/error.rs::tests::initial_admin_decision_and_error_mapping`：空表 Create、非空 SkipExisting。
4. 更新 `crates/mf-config/src/lib.rs::tests::jwt_configuration_is_validated`：移除旧 seed 断言，保留 JWT 必填/长度/TTL/脱敏。

## 关键证据位置

- 门禁与测试：`cargo test --workspace` 输出 11 passed / 0 failed；本报告记录命令与结果。
- 隔离库 smoke：临时库 `mf_req013_smoke_*`、`mf_req013_override_*`、`mf_req013_migrate_*`；验证后已 DROP，真实库 `model-ferry` 未写入。
- 构建缓存说明：fresh `feature-REQ-013/target` 在 `ring` 的 C 构建脚本处失败（本机 `gcc -E` exit 1），门禁与 smoke 均复用 `code/target` 中已有的 `ring` 产物；未修改依赖或构建配置。
