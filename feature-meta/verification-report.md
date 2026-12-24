# REQ-014 验证报告（Dev 自验 / Handoff）

## 结论

REQ-014 管理员账号管理后端已实现，覆盖 AC-001~AC-006 的实现面。Rust 门禁全部 exit 0，`cargo test --workspace` 为 **14 passed / 0 failed**（既有 11 + 新增 3，≤4 预算）。隔离 PostgreSQL/HTTP smoke 验证了 super_admin 列表、创建、编辑、重置密码、修改自己密码、内置 `admin` 隐藏与保护、统一错误码、会话撤销与保留当前会话等主链路。未新增迁移、未引入 Redis 或新依赖，`backend/migrations` 零改动。QA Pre-merge TC-001~TC-006（尤其普通 admin 403、未登录 401、keyword 模糊、审计 SQL 明细、密码哈希前缀与并发冲突）留待执行。

## 分支与提交

- 分支：`feature/REQ-014`（基线 `develop @ b68cc32`，worktree 起点 `4e35e93` 为 BA 分配提交）
- 实现提交：`8bcb934`（`[Dev] 实现管理员账号管理后端 API (关联: REQ-014)`，12 files，+1006 −4）
- 文档提交：`c32a19f`（`[Dev] 补充管理员账号管理文档 (关联: REQ-014)`，2 files，+27）
- 本文件与 `status.md`/`traceability.md` 所在提交为 feature-meta 记录；最终 HEAD 以 `git log -1` 为准
- 相对 `develop @ b68cc32`：代码+文档共 14 files，+1033 −4（另 BA 分配 commit 的 `feature-meta/manifest.json` 变动不计入本 Dev 改动）；无迁移文件改动

## 快速门禁（实际执行）

工作目录 `E:\Work\Anchnet_Project\Rust\model-ferry\feature-REQ-014`，`CARGO_TARGET_DIR=../code/target`：

| 命令 | exit | 结果 |
|------|------|------|
| `cargo fmt --all --check` | 0 | 无格式差异 |
| `CARGO_TARGET_DIR=../code/target cargo clippy --workspace --all-targets -- -D warnings` | 0 | 0 warning |
| `CARGO_TARGET_DIR=../code/target cargo build --workspace` | 0 | 构建成功 |
| `CARGO_TARGET_DIR=../code/target cargo test --workspace` | 0 | **14 passed / 0 failed** |

测试分布：`mf-admin` lib 6（既有 3 + 新增 3）、`http` 3、`shutdown` 1、`mf-config` 2、`mf-store` 2、gateway/mf-obs/doc-tests 0。

## 自动化测试（新增 3 条，全部 PASS）

1. `backend/src/modules/admin_users/validation.rs::tests::username_email_and_display_name_boundaries`
   - username 3~64 边界、允许字符与非法 `@`/空白；email `^\S+@\S+$` 形状、空白与空本地/域部分；display_name 非空白与 64 字符边界。
2. `backend/src/modules/admin_users/validation.rs::tests::password_role_status_and_builtin_rules`
   - 密码 ≥8；改密相同/过短；role 仅 `admin`/`super_admin`；status 仅 `active`/`disabled`；内置账号精确匹配 `admin`（`Admin`/`admin2` 不算）。
3. `backend/src/modules/admin_users/validation.rs::tests::self_role_or_status_guard`
   - 仅当前管理员本人且请求携带 role 或 status 时拒绝；他人或仅 display_name/email 不误伤。

既有 11 条测试全部保持 PASS，未放宽或重写。

## 隔离 PostgreSQL/HTTP smoke（PASS）

环境：PostgreSQL 17.10（`D:\ProgramData\pgsql\bin`），临时集群 `feature-REQ-014/.aw-tmp-req014/pg`，端口 **55523**；`mf-admin` 监听 `127.0.0.1:18123`；`DB_AUTO_MIGRATE=true`、测试用 `JWT_SECRET`；真实库 `model-ferry` 未连接。验证结束已停止服务、停止 PostgreSQL 并删除临时目录。

结果（HTTP 状态码 + 响应要点）：

```text
login admin (default)                 200
GET admin-users (only built-in admin) 200 {"items":[],"total":0,"page":1,"page_size":20}
POST create alice (admin)             201 email=Alice@Example.COM, status=active, has password_hash=false, has updated_at=true
POST create bob (super_admin)         201
GET admin-users                       200 total=2, names=[bob,alice], contains admin=false
POST create duplicate lower(email)    409 conflict
POST create username=admin            400 invalid_request
GET page=0 / page_size=101            400 invalid_request / 400 invalid_request
PATCH built-in admin                  404 not_found
PATCH self role=admin                 400 cannot_modify_self
PATCH alice display_name/email/role   200 字段生效、email 原样保留
login alice (old password)            200
POST reset alice password             204 body empty
GET /me with alice old token          401 unauthorized
login alice (new password)            200
PATCH alice status=disabled           200
login disabled alice                  403 account_disabled
POST auth/change-password admin       204 body empty
GET /me token A (current)             200
GET /me token B (other session)       401 unauthorized
login admin old password              401 invalid_credentials
login admin new password              200
change-password wrong current         400 invalid_request
```

未在 smoke 中单独执行：普通 admin 对四个 admin-users 端点的 403、无 token 401、`keyword` 模糊命中、SQL 审计 detail 精确断言、`password_hash` 前缀 `$argon2id$` 查询、并发唯一键竞争；这些属于 QA TC-001~TC-006 覆盖范围。

## 实现摘要

- 路由：`backend/src/api/routes/admin/admin_users.rs` 挂载 `/api/admin/v1/admin-users`（`GET/POST /`、`PATCH /{id}`、`POST /{id}/reset-password`）；`routes/admin/mod.rs` 新增 `RequireSuperAdmin` 提取器包裹 `AdminAuth`，非 `super_admin` 返回 403 `forbidden`；`routes/admin/auth.rs` 新增 `POST /auth/change-password`。
- 模块：`backend/src/modules/admin_users/{validation,dto,repository,service,error}.rs`；纯函数校验、事务写入与审计；复用 `modules/auth` 的 Argon2、会话与审计表模式；所有管理员列表/写入走 writer。
- 数据与审计：列表始终 `username <> 'admin'`，`ORDER BY created_at DESC, id ASC`，返回 `updated_at` 且不返回 `password_hash`；创建 201、编辑 200（显式 `updated_at=now()`）、重置密码/修改自己密码 204；`admin_user_created`/`admin_user_updated`/`admin_password_reset`/`admin_password_changed` 均含 actor/target/request_id 且不含密码/哈希/令牌；`admin_users.updated_at` 由每次 UPDATE 显式刷新。
- 错误包：`ApiError` 新增 `forbidden`(403)、`conflict`(409)、`cannot_modify_self`(400)，全部沿用统一 envelope 与 `request_id`。
- 安全性：内置 `admin` 精确识别，列表不可见，PATCH/重置目标返回 404 且不泄露存在性；重置密码撤销目标全部会话；修改自己密码保留当前会话、撤销其它会话；`current_password` 错误/新密码相同/过短均 400 `invalid_request`。
- 文档：README 增加“修改当前管理员密码”与“管理员账号管理（仅 super_admin）”章节；CHANGELOG Unreleased 增加 REQ-014 条目。

## 偏差、风险与未验证项

- **异步/QA 未验证**：普通 admin 403、未登录 401、keyword 模糊、审计 detail 精确内容、`$argon2id$` 前缀、并发唯一冲突、真实库与远程 CI；由 QA TC-001~TC-006 覆盖。
- **不变量说明**：未额外实现“至少保留一个 active super_admin”的计数守卫；内置 `admin` 恒为 active super_admin 且 API 不可见不可改，同时禁止修改自己的 role/status，已保证无法通过 API 归零（与 `test-cases.md` 未覆盖/待观察一致）。
- **环境风险**：本机 fresh `feature-REQ-014/target` 仍可能受既有 `gcc -E` 异常影响，门禁与 smoke 复用 `code/target`；未修改依赖或构建配置。远程 Linux CI 未执行。
- 默认密码 `model_ferry@123` 为公开初始凭据；部署后需通过 `/auth/change-password`（内置 admin 可改）立即更换，smoke 中已验证该流程。
