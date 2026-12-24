# REQ-014 追溯性矩阵

- 需求：REQ-014 管理员账号管理（后端，仅超级管理员）
- 分支：`feature/REQ-014`（基线 `develop @ b68cc32`，BA 分配提交 `4e35e93`）
- 实现提交：`8bcb934`；文档提交：`c32a19f`；最终 HEAD 以 `git log -1` 为准
- 新增自动化测试：3 条纯逻辑测试（预算 ≤4），全部 PASS；既有 11 条全 PASS
- 验证环境：Rust 1.97.1 / Windows；隔离 PostgreSQL 17.10（端口 55523）+ `mf-admin` HTTP 18123；真实库 `model-ferry` 未读写

| AC | 代码位置 | 自动化测试 | 手工/异步验证 | 状态 |
|----|----------|------------|---------------|------|
| AC-001 RBAC：仅 super_admin 访问管理员管理接口 | `backend/src/api/routes/admin/mod.rs`（`RequireSuperAdmin` 提取器，`admin.is_super_admin()` 否则 403 `forbidden`）、`admin_users.rs` 四个端点均使用该提取器；`auth.rs` change-password 仅需 `AdminAuth` | `self_role_or_status_guard`（相关纯逻辑）；既有 `initial_admin_decision_and_error_mapping` 回归 | smoke：无 token 未单独测；super_admin 列表 200；普通 admin 403 与未登录 401 待 QA TC-001 | 部分验证（super_admin 通过；403/401 QA） |
| AC-002 列表隐藏内置 admin、分页/关键字/字段 | `backend/src/modules/admin_users/repository.rs`（`username <> 'admin'`、keyword ILIKE、`ORDER BY created_at DESC, id ASC`、LIMIT/OFFSET、count）、`service.rs::list`（page≥1、1≤page_size≤100、offset 溢出保护）、`dto.rs::AdminUserListResponse` | `username_email_and_display_name_boundaries`（校验边界） | smoke：仅 admin 时 `items=[] total=0`；创建 alice/bob 后 `total=2` 且无 admin；响应含 `updated_at`、无 `password_hash`；`page=0`/`page_size=101` → 400 invalid_request；keyword 模糊与分页翻页待 QA TC-002 | 已部分验证（keyword QA） |
| AC-003 创建管理员（校验/唯一/保留名/审计） | `validation.rs`（username/email/display_name/password/role）、`service.rs::create`（预检 + 23505 映射 409、Argon2id、201、事务审计 `admin_user_created`）、`repository.rs::insert_admin_user` | `username_email_and_display_name_boundaries`、`password_role_status_and_builtin_rules` | smoke：alice/bob 201；email 原样 `Alice@Example.COM`；响应无哈希；重复小写邮箱 409 conflict；保留名 `admin` 400 invalid_request；alice 新密码登录 200；审计/哈希前缀待 QA TC-003 | 已部分验证（DB 审计 QA） |
| AC-004 编辑/启停/内置保护/重置密码 | `service.rs::update/reset_password`、`repository.rs`（`FOR UPDATE`、COALESCE 更新 + `updated_at=now()`、邮箱唯一预检、撤销全部目标会话）、`validation.rs::modifies_own_role_or_status` | `self_role_or_status_guard`、`password_role_status_and_builtin_rules` | smoke：PATCH 内置 admin 404 not_found；修改自己 role 400 cannot_modify_self；PATCH alice display_name/email/role 200；重置 204 后旧 token 401、新密码登录 200；停用后登录 403 account_disabled；审计明细待 QA TC-004 | 已部分验证（审计 QA） |
| AC-005 修改自己密码 | `backend/src/api/routes/admin/auth.rs::change_password`、`service.rs::change_password`（`password_change_is_valid`、当前密码 Argon2 校验、更新哈希、`revoke_other_sessions` 保留当前、审计 `admin_password_changed`） | `password_role_status_and_builtin_rules`（相同/过短密码判定） | smoke：admin 两次登录 token A/B；改密 204；token A `/me` 200、token B 401；旧密码登录 401、新密码 200；错误 current_password 400 invalid_request；内置 admin 改默认密码可用；审计待 QA TC-005 | 已部分验证（审计 QA） |
| AC-006 门禁、回归、文档、迁移零改动 | `README.md` 管理员认证/账号管理章节、`CHANGELOG.md` Unreleased；无迁移改动 | 全量 `cargo test --workspace` 14 passed（新增 3、既有 11） | `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace` 均 exit 0；`git diff b68cc32 -- backend/migrations` 为空；portal/gateway/健康检查/登录/登出/me 行为由既有测试回归 | 已验证（本地）；QA TC-006 与远程 CI 待执行 |

## 新增自动化测试清单（全部 PASS）

1. `backend/src/modules/admin_users/validation.rs::tests::username_email_and_display_name_boundaries`：username 3~64/字符集、email 形状与空白、display_name 非空白/64 边界。
2. `backend/src/modules/admin_users/validation.rs::tests::password_role_status_and_builtin_rules`：密码 ≥8、改密相同/过短、role/status 白名单、内置 `admin` 精确匹配。
3. `backend/src/modules/admin_users/validation.rs::tests::self_role_or_status_guard`：仅当前管理员本人且携带 role/status 时拒绝。

## 关键证据位置

- 门禁与测试：本报告 `verification-report.md`；`cargo test --workspace` 输出 14 passed / 0 failed。
- 隔离 smoke：端口 55523 临时集群、HTTP 18123；验证后已停止并删除临时目录，真实库未连接。
- 未验证：普通 admin 403/未登录 401、keyword 模糊、审计表 SQL 明细、`$argon2id$` 前缀、并发唯一冲突；均由 QA TC-001~TC-006 覆盖。
