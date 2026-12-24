# REQ-009 状态

- 需求：供应商 / 渠道 / 渠道密钥池管理
- 分支：`feature/REQ-009`（基线 `131d21f`，父 `develop @ 48f74eb`）
- 状态：开发中（前后端片完成，待 QA）
- 更新：2026-12-25
- 范围（后端片已完成）：
  - 迁移：`backend/migrations/0011_providers_channels.sql`（`providers`/`channels`/`channel_keys`，CHECK/外键/唯一索引/辅助索引/中文表列注释；不改 `0001~0010`）。
  - 配置与加密：`CHANNEL_SECRET_KEY`（标准 base64 32 字节；`APP_ENV=prod` 必填，dev/test 缺省由 `JWT_SECRET` 域分离派生并启动 WARN）；`modules/channels/crypto.rs` 使用 `ring::aead` AES-256-GCM，密文 `v1:` + base64(12B 随机 nonce || ciphertext+tag)，仅暴露 `secret_last4`。
  - 模块与路由：`modules/providers/*`、`modules/channels/*`（含 `keys.rs`）；`api/routes/admin/{providers,channels}.rs` 挂 `/api/admin/v1/providers`、`/api/admin/v1/channels`（CRUD + `/channels/{id}/keys` CRUD + `/channels/{id}/test` 占位 200 `not_implemented`，不联网）。
  - 校验与守卫：provider `code` 唯一不可改、引用中删除 409；channel 供应商存在、`base_url` http/https ≤255、`weight 0..=1000`、同供应商小写 name 唯一、有 key 删除 409；channel_key `label` 同渠道小写唯一、`secret` 8..=512、`priority_group` primary/fallback、`expires_at` 可空且 PATCH 显式 null 清空、跨渠道 404、轮换 secret 重新加密。
  - 审计：`provider_/channel_/channel_key_` × created/updated/deleted 共 9 动作，带 `request_id`/`ip_address`，detail 不含 secret/ciphertext。
  - 测试：后端新增 9 条（crypto 往返/格式/篡改/错误密钥/last4、配置解析与 prod 必填、provider 边界、channel 边界、key 边界与删除守卫、label LIKE 转义、expires_at 缺省/null），既有 49 条保持通过（共 58）。
  - 文档：根 `README.md`、`backend/README.md`、`.env.example`、`CHANGELOG.md`。
- 依赖：无新增第三方依赖（`base64`/`ring` 为既有 workspace 依赖），未引入 Redis；未改 `0001~0010`。
- 前端片②（已完成）：admin `/channels` 页（渠道/供应商 Tabs、筛选/分页/新建/编辑/删除、密钥池 Drawer、连通性测试占位提示）、`api/{providers,channels}.ts`、路由与 `PLACEHOLDER_NAV_ITEMS` 过滤；密钥仅创建/轮换时输入，列表仅显示 `••••`+末 4 位。BUG-023：portal `KeysPage` fallback key 改为 `assign-none`/`rename-none`，并新增 portal 回归测试断言无 duplicate-key console error。前端新增 2 条 admin 测试（共 23）与 1 条 portal 测试（共 8）；`frontend/README.md`、`CHANGELOG.md` 已更新。
- 待 QA：真实 PG 应用迁移 0011 校验表/约束/索引/注释；AC-001~AC-009 集成与浏览器 E2E；密钥密文前缀/无明文回显；删除守卫/名称唯一；占位测试不联网；审计无敏感字段；既有功能回归。
