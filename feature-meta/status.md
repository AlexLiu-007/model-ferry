# REQ-013 状态

- 需求：REQ-013 超级管理员自动初始化 + 管理员角色约束
- 分支：`feature/REQ-013`
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 实现提交：`78b2148`（`[Dev] 实现超级管理员自动初始化与禁止注册 (关联: REQ-013)`）；本文件所在提交记录 feature-meta，最终 HEAD 以 `git log -1` 为准
- 工具链：Rust 1.97.1（x86_64-pc-windows-gnu）；PostgreSQL 17.10 本地隔离库
- 测试：`cargo test --workspace` **11 passed / 0 failed**；新增 2 条（配置覆盖与校验、register/signup 404），符合预算 ≤2
- 冒烟：隔离空库首次 serve 自动创建 `admin/super_admin`；默认密码登录、JWT 与 `/me` role 正确；重启幂等；`migrate` 不初始化；`ADMIN_INITIAL_*` 覆盖生效；旧 `ADMIN_SEED_*` 被忽略；非法配置 exit 1
- 文档：根 `README.md`、`.env.example`、`frontend/README.md`、`CHANGELOG.md`；无新迁移，迁移文件零改动
- 未验证/风险：QA Pre-merge TC-001~006 待执行；真实库 `model-ferry` 未读写；本机 fresh `feature-REQ-013/target` 构建受 `gcc -E` 异常阻塞，门禁复用 `code/target` 缓存；默认密码 `model_ferry@123` 上线后必须立即修改
