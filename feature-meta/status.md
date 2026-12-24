# REQ-019 状态

- 需求：租户 API Key 管理（虚拟密钥）
- 分支：`feature/REQ-019`（基线 `6014b78`，父 `develop @ 05f26aa`）
- 状态：开发中（前后端片完成，待 QA）
- 更新：2026-12-25
- 范围：
  - 后端迁移：`backend/migrations/0010_virtual_keys.sql`（`virtual_keys`，CHECK/FK/UNIQUE(key_hash)/3 索引/中文注释；未改 `0001~0009`；不建 usage 表）。
  - 后端模块：`modules/virtual_keys/{mod,dto,repository,service,validation}.rs`；`generate_key_from_bytes`（`sk-mf-` + 32B base64url、`key_prefix` 前 12、SHA-256，使用 workspace `ring`）；name 1~64、status、每租户上限 100、`visible_to`/`can_manage`/`can_assign`、`next_disabled_at`。
  - portal 路由：`api/routes/portal/keys.rs`（`POST/GET /api/portal/v1/keys`、`GET/PATCH/DELETE /api/portal/v1/keys/{id}`）；创建明文仅返回一次；owner 全部 / member 自己创建+分配给自己；成员不可分配；可见无权 403、不可见 404。
  - admin 路由：`api/routes/admin/keys.rs`（`GET /api/admin/v1/tenants/{id}/keys`、`PATCH /api/admin/v1/tenants/{id}/keys/{key_id}` 仅启停）；无创建/删除/分配/改名。
  - 审计：`virtual_key_created`/`virtual_key_updated`/`virtual_key_deleted`（`target_type='virtual_key'`，带 `request_id`/`ip_address`，不含 secret/hash）。
  - 文档：根 `README.md`、`backend/README.md`、`CHANGELOG.md`。
- 依赖：无新增依赖（复用 workspace `ring`/`base64 0.22`）；未引入 Redis；未改 `0001~0009`。
- 测试：后端新增 7 条（密钥格式/前缀/哈希、name/status 校验、可见性与权限矩阵、上限与分配规则、disabled_at 规则、keyword 转义、PATCH assigned null/缺省解析）；既有 42 条保持通过（当前共 49 条）。
- 前端片：portal `/keys` 页（列表/筛选/分页、创建弹窗一次性密钥+复制、owner 分配、member 权限差异、改名/启停/分配/删除）、admin 租户页「API Key」抽屉（只读 + 启停）、`apps/{portal,admin}/src/api/keys.ts`、portal 菜单/路由；前端新增 3 条测试（portal 2 + admin 1），`frontend/README.md` 与 `CHANGELOG.md` 已更新。
- 待 QA：迁移 0010 真实 PG 结构/约束/索引/注释；AC-001~AC-008 集成与浏览器 E2E；审计无敏感字段；REQ-008/017/018 回归。
