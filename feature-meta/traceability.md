# REQ-006 追溯性矩阵

- 分支：`feature/REQ-006`（基线 `develop @ e4e6b34`）
- 新增自动化测试：后端 2 条核心安全测试（客户端 IP/CIDR、信封/AAD/篡改）；另新增 `mf-config` 配置测试与 HTTP 明文拒绝测试各 1，合计后端新增 4（≤4）；前端新增 3（≤3），既有 8 条改为加密协议断言，未删除/放宽语义
- QA 待验：真实 PG 迁移、双实例挑战消费、浏览器 DevTools、非安全上下文、日志/审计抽样

| AC | 代码位置 | 自动化测试 | 手工/未验证 | 状态 |
|----|----------|------------|-------------|------|
| AC-001 迁移 0004 | `backend/migrations/0004_audit_ip_address.sql` | —（QA psql） | fresh/升级、inet 可空、注释 25/25、0001~0003 未变 | 实现完成 |
| AC-002 客户端 IP | `api/middleware/client_ip.rs`、`request_id.rs`、`routes/mod.rs`、`bootstrap/server.rs`、`mf-config` `TrustedProxies/ProxyCidr` | `resolves_peer_forwarded_and_real_ip_with_trust_rules`、`trusted_proxies_and_credential_key_configuration` | 真实连接日志 `client_ip`、IPv6、非法 `TRUSTED_PROXIES` 启动 | 实现完成；纯函数已验证 |
| AC-003 审计 IP | `modules/auth/{repository,service,error}.rs`、`modules/admin_users/service.rs`、admin 路由 | 既有认证/管理员测试回归（DB 集成由 QA） | 8 类 action 的 `ip_address`、`admin_seeded` NULL | 实现完成；QA |
| AC-004 迁移 0005/原子消费 | `0005_credential_challenges.sql`、`auth/repository.rs`、`auth/credential.rs` | 信封单测覆盖哈希/解密路径；消费 SQL 由 QA | 表结构/注释/索引、重放/过期/key 不匹配 | 实现完成；QA |
| AC-005 加密信封/四类接口 | `modules/auth/credential.rs`、`dto.rs`、admin 路由、前端 `api/credentialCrypto.ts`/`auth.ts`/`admin-users.ts` | 后端 `envelope_round_trip_rejects_tampering_and_aad_mismatch`；前端登录/改密/创建/重置测试（真实 WebCrypto 解密校验） | 浏览器端到端、错误密码 401、停用 403 | 实现完成 |
| AC-006 跨副本/密钥配置 | `CredentialKeys::from_config`、`mf-config`、共享 PG 表 | 配置缺私钥 fail-fast 断言 | 双实例 A 发挑战 B 消费、重放、TTL、私钥脱敏日志 | 实现完成；QA |
| AC-007 前端 WebCrypto/无明文 | `api/credentialCrypto.ts`、`api/*.ts`、测试 | 新增 AAD/篡改、WebCrypto 不可用、管理员创建/重置信封测试；登录/改密断言无明文字段 | DevTools Network、非安全上下文真实浏览器 | 实现完成；QA |
| AC-008 明文拒绝/回归 | 四端点 DTO `deny_unknown_fields`、路由 | `credential_endpoints_reject_plaintext_and_invalid_purpose`；既有后端 14 条通过 | 混合请求、旧客户端 body、审计无敏感材料 | 实现完成 |
| AC-009 门禁/文档/范围 | README、backend README、frontend README、`.env.example`、CHANGELOG | `cargo fmt --check`、`cargo clippy -D warnings`、`cargo build`、`cargo test`、前端 typecheck/lint/test/build | 迁移仅 0004/0005；无新前端依赖 | 见验证报告 |

## 新增/适配测试

后端：
1. `api::middleware::client_ip::tests::resolves_peer_forwarded_and_real_ip_with_trust_rules`
2. `modules::auth::credential::tests::envelope_round_trip_rejects_tampering_and_aad_mismatch`
3. `mf-config` `trusted_proxies_and_credential_key_configuration`
4. `credential_endpoints_reject_plaintext_and_invalid_purpose`

前端：
9. `WebCrypto 信封绑定 challenge 作为 AAD 且篡改后无法解密`
10. `WebCrypto 不可用时拒绝登录且不发送请求`
11. `管理员创建与重置密码只提交加密信封`

## 未验证/风险

- P1（交 QA）：无隔离 PG 下的真实迁移/挑战消费/跨副本测试证据；日志与审计的实际 `ip_address` 未抽样。
- P2（交 QA）：浏览器 DevTools Network 无明文、`crypto.subtle` 缺失场景、真实反向代理头解析。
- P3：挑战清理为机会式（过期 5 分钟后删除），长期高频部署需监控表增长。
