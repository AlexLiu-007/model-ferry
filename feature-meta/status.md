# REQ-004 状态

- 需求：REQ-004 管理员认证闭环（后端 `mf-admin`）
- 分支：`feature/REQ-004`
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 实现提交：`51d3680`（配置校验与脱敏、Argon2id 密码、HS256 JWT、种子管理员、login/me/logout、Bearer 会话校验、primary 读写审计、错误包与文档）；本文件所在提交更新 feature-meta，最终 HEAD 以 `git log -1` 为准。
- 快速门禁：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo build --workspace`、`cargo test --workspace`（9 passed / 0 failed，既有 5 + 新增 4）、`git diff --check` 全 PASS；新增测试 4/4 预算内，默认单测不依赖真实 DB。
- 隔离库自验：隔离 PostgreSQL 17.10 端口 55484、HTTP 18086/18087，e2e 全 PASS：配置缺失/过短/非法 TTL/部分 seed fail-fast；`migrate` 不 seed；首次 serve 创建 1 个 Argon2id PHC 管理员（email 原样、role=admin、status=active）并写 `admin_seeded`；重启/改 seed 不重复不覆盖、未配置跳过；用户名及大小写变体邮箱登录 200、JWT claims/session/默认 TTL 28800 正确；错误密码/未知账号统一 401 `invalid_credentials`、禁用 403 `account_disabled`、非法请求 400 `invalid_request`；`/me` 有效 200、缺失/伪造/撤销/过期/禁用 401 `unauthorized`；logout 204 仅撤销当前会话、重复 401、另一会话不受影响；`login_success`/`login_failed`/`logout`/`admin_seeded` 审计及 request_id 关联正确；日志/审计/响应无测试密码、JWT secret、完整 token；日志脱敏最终复扫 22 个文件 0 命中。
- 改动范围：仅 admin 接口面新增 `/api/admin/v1/auth/*`；未改 portal/gateway、健康检查、迁移 `0001~0003`，无新迁移、无 Redis；新增依赖限于 `argon2`、`jsonwebtoken`、`chrono` 及既有 `sqlx`/`thiserror`/`uuid(serde)` 直接声明。
- 未验证/风险：真实库 `model-ferry` 未连接未写入（所有 DB 验证在隔离库）；远程 Linux CI、Docker、sccache/cargo-sweep 未执行；并发登录/登出压力及审计写失败故障注入未测；登录限速/锁定、刷新令牌等按需求不在范围。证据与 Handoff 见 `feature-meta/verification-report.md`、`feature-meta/traceability.md`，日志保留在 `.aw/tmp/REQ-004/dev-logs/`。
