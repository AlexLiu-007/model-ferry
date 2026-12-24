# REQ-006 验证报告（Dev 自验 / Handoff）

## 结论

来源 IP 审计与凭证传输加密已实现：迁移 0004/0005、`TRUSTED_PROXIES`/CIDR 解析、`ClientIp` 中间件、审计 `ip_address`、一次性挑战 + RSA-OAEP-SHA256/AES-256-GCM 信封、明文拒绝、前端 WebCrypto 统一加密。后端与前端自动化测试通过；真实 PG 迁移、双实例、浏览器 DevTools 由 QA 验证。

## 分支与提交

- 分支：`feature/REQ-006`（基线 `develop @ e4e6b34`，BA 分配提交 `448f688`）
- 提交：`[Dev] 实现来源 IP 审计与凭证传输加密 (关联: REQ-006)`（最终 HEAD 以 `git log -1` 为准）
- 迁移：新增 `0004_audit_ip_address.sql`、`0005_credential_challenges.sql`；`0001~0003` 未修改

## 门禁（worktree，2026-12-24）

| 命令 | exit | 结果 |
|------|------|------|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 0 | 通过，0 warning |
| `cargo build --workspace --offline` | 0 | 通过 |
| `cargo test --workspace --offline` | 0 | 18 passed / 0 failed：`mf-admin` lib 8、http 4、shutdown 1；`mf-config` 3；`mf-store` 2（基线 14 + 新增 4） |
| `npm run typecheck` | 0 | 通过 |
| `npm run lint` | 0 | 0 warning |
| `npm run test:admin` | 0 | **11 passed / 0 failed**（既有 8 适配 + 新增 3） |
| `npm run build:admin` | 0 | 通过（既有 AntD chunk >500kB 提示） |

环境注意：本机 `gcc` 的 DLL 搜索需将 `D:\ProgramData\msys64\mingw64\bin` 与 `usr\bin` 置于 PATH 最前，否则 `ring` 构建会因 `cc1.exe` 加载到 pgsql 的旧 DLL 失败；`frontend/node_modules` 通过本地目录联接复用已安装依赖（gitignore，不提交）。

## 测试详情

- 既有后端 14 条语义保持通过；新增：
  1. 客户端 IP 纯函数（默认忽略 XFF、受信 peer、从右向左、全受信回退 X-Real-IP、非法回退、IPv6、CIDR、IPv4-mapped）；
  2. 信封 RSA-OAEP + AES-GCM 解密、AAD 不匹配、密文/密钥篡改、key_id 不匹配；
  3. `TRUSTED_PROXIES`/`AUTH_LOGIN_KEY_ID` 解析与非法 fail-fast、非 dev 缺私钥失败、私钥 Debug 脱敏；
  4. 登录明文/混合明文 400、挑战 purpose 缺失/非法 400。
- 前端既有 8 条改为加密协议断言：登录与改密测试通过真实 WebCrypto 解密信封校验明文操作内容，并断言请求体无 `password`/`current_password`/`new_password`。
- 前端新增 3 条：AAD/篡改、WebCrypto 不可用不提交、管理员创建/重置仅提交信封。
- 环境说明：worktree 无 `node_modules`，验证时使用本地 `frontend/node_modules` 目录联接（gitignore，不提交）；jsdom 无 `subtle` 时 setup 注入 Node `webcrypto`，未 mock 被测编解码逻辑。

## 实现要点

- 迁移 0004：`audit_logs.ip_address inet` 可空 + 中文列注释。
- 迁移 0005：`credential_challenges(challenge_hash bytea PK, purpose CHECK, key_id, expires_at, used_at, created_at)` + 过期索引 + 中文注释；只存 SHA-256 哈希。
- `TRUSTED_PROXIES` 默认空；std 实现 IPv4/IPv6 CIDR；非法条目启动失败并含变量名；`ConnectInfo<SocketAddr>` + `into_make_service_with_connect_info`；请求日志含 `client_ip`。
- 审计：`AuditEntry.ip_address` 写入 `CAST($8 AS inet)`；auth 登录成功/失败/登出与管理员创建/编辑/重置/改密均带 IP；`admin_seeded` 为 NULL。
- 凭证：`GET /api/admin/v1/auth/credential-challenge?purpose=...` 返回 `{challenge_id,key_id,algorithm,public_key_jwk,expires_at}`，TTL 120s；原子 `UPDATE ... RETURNING` 消费；RSA-OAEP-SHA256 解 AES key，AES-256-GCM AAD=challenge_id；统一 400 `invalid_request`。
- 密钥：`AUTH_LOGIN_PRIVATE_KEY` base64 PKCS8 DER 或 PEM，`AUTH_LOGIN_KEY_ID` 默认 `v1`；dev 缺失临时生成 RSA-2048 并 WARN，非 dev fail-fast；`SecretString` Debug 脱敏。
- 前端：`api/credentialCrypto.ts` 仅用 WebCrypto；登录/改密/管理员创建/重置先取挑战再提交 `{credential}`；无 `crypto.subtle` 时抛错且不发请求。

## 未验证 / 风险（交 QA）

1. **P1 真实数据库与多副本**：隔离 PG 上执行 0004/0005、检查注释/索引、A 实例发挑战 B 实例消费、重放/过期/key 不匹配、`used_at`、只存哈希。
2. **P1 审计 IP**：8 类 action 的 `ip_address` 非空且为真实来源（`127.0.0.1`/`::1`），`admin_seeded` NULL，detail 无密码/哈希/令牌/密文。
3. **P1 浏览器 DevTools**：登录/改密/创建/重置的 Network payload 无明文字段/值；非安全上下文提示且不发请求；错误后重新获取挑战可重试。
4. **P2 反向代理**：真实多级代理与 `TRUSTED_PROXIES` 配置、IPv6 绑定、伪造/超长/注入型 XFF 不 500 且回退正确；日志无原始恶意头。
5. **P2 私钥安全**：非 dev 缺私钥/非法私钥 fail-fast；日志/Debug/审计无私钥或密文；多副本共享 key_id。
6. **P3 清理**：过期挑战机会式删除，长期运行需监控表增长。

## 偏离

- 无功能性偏离。测试环境通过 PATH 修正 MSYS2 DLL 冲突；未修改依赖版本或提交 node_modules。
