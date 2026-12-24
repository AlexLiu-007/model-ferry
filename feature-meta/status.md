# REQ-006 状态

- 需求：REQ-006 请求来源 IP 记录 + 凭证传输加密
- 分支：`feature/REQ-006`（基线 `develop @ e4e6b34`，BA 分配提交 `448f688`）
- 状态：开发完成，待 QA Pre-merge（后端/前端门禁已跑；真实多副本、浏览器 DevTools 与迁移由 QA 验证）
- 更新：2026-12-24
- 范围：`backend`（迁移 0004/0005、来源 IP 中间件、审计、凭证挑战/加解密、配置）、`frontend/apps/admin`、`.env.example`、README/backend README/frontend README/CHANGELOG、`feature-meta`
- 依赖：新增后端 direct deps `rsa`/`ring`/`base64`/`sha2`/`rand`（均为 Cargo.lock 已锁定版本）；未新增前端依赖
- 测试：后端 workspace 18 条通过（既有 14 + 新增 4：client IP 纯函数、信封/AAD/篡改、config 代理与密钥、HTTP 明文拒绝）；前端 11 条通过（既有 8 适配加密协议 + 新增 3）
- 门禁：后端 fmt/clippy -D warnings/build/test 全绿；前端 typecheck/lint/test/build 全绿（详见验证报告）
- 待 QA：真实 PG 迁移与 `mf-admin serve` 双实例、DevTools Network、浏览器安全上下文；见验证报告
- 最终 HEAD 以 `git log -1` 为准
