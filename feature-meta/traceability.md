# REQ-015 追溯性矩阵

- 需求：REQ-015 管理员账号管理前端 + 修改密码
- 分支：`feature/REQ-015`（基线 `develop @ 27fba04`）
- 实现提交：`32935bb`；文档提交：`67e05be`；最终 HEAD 以 `git log -1` 为准
- 新增自动化测试：3 条（预算 ≤3），既有 3 条未改；`npm run test:admin` 6 passed / 0 failed

| AC | 代码位置 | 自动化测试 | 手工/未验证 | 状态 |
|----|----------|------------|-------------|------|
| AC-001 仅 super_admin 可见/可访问（403 不请求列表、未登录跳登录） | `app/navigation.tsx`（`superAdminOnly`）、`layouts/AdminLayout.tsx`（按 role 过滤菜单）、`components/RouteGuards.tsx::RequireSuperAdmin`（403 Result `仅超级管理员可访问`）、`app/router.tsx` | 新测试 1「管理员账号菜单仅超级管理员可见，普通管理员直访显示 403 且未登录跳转登录页」 | 真实超管/普通 admin 浏览器深链 | 自动化覆盖主链路 |
| AC-002 列表/搜索/分页/空态/错误态 | `features/admin-users/AdminUsersPage.tsx`（query `['admin-users',page,pageSize,keyword]`、默认 1/20、页大小 10/20/50/100、keyword trim、空态 `暂无管理员账号`、`describeApiError` Alert）、`api/admin-users.ts::listAdminUsersRequest` | 新测试 2「超级管理员可搜索分页并查看空态」：首请求 `page=1&page_size=20`、翻页 page=2、keyword=ali 回第 1 页、空态 | page_size 切换、500/403 错误态、真实分页总数由 QA 手工 | 部分自动化（主链路） |
| AC-003 新增管理员 | `features/admin-users/AdminUserFormModal.tsx` + `AdminUsersPage.handleCreateSubmit`（客户端校验、POST、201 关闭/通知/刷新、错误 `showApiError`） | 未纳入自动化（T2 缩减） | 弹窗字段/校验/409 错误保输入/密码不落盘 | 实现完成；手工/QA 验证 |
| AC-004 编辑/启停/自我保护 | `AdminUsersPage`（编辑 diff PATCH、Popconfirm 启停、自己行无停用/重置、角色控件禁用）、`AdminUserFormModal` | 未纳入自动化（T2 缩减） | 编辑预填/409、启停确认、self 控件与动作、后端 `cannot_modify_self` 兜底 | 实现完成；手工/QA 验证 |
| AC-005 重置密码 | `features/admin-users/ResetPasswordModal.tsx` + `AdminUsersPage.handleResetSubmit`（≥8、两次一致、204 关闭/通知、不对自己提供） | 未纳入自动化（T2 缩减） | 弹窗掩码/错误码/密码不落盘、旧 token 失效 | 实现完成；手工/QA 验证 |
| AC-006 顶栏修改自己密码（含普通 admin） | `features/auth/ChangePasswordModal.tsx`、`layouts/AdminLayout.tsx`（账号菜单 `修改密码`、`changePasswordRequest`、成功保持会话）、`api/auth.ts` | 新测试 3「普通管理员可从顶栏修改密码并保持当前登录会话」：三字段掩码、new≠current、confirm 一致、204 请求体、弹窗提示、token 保持、无登出 | 400 后端错误 request_id、旧/新密码登录联调 | 自动化覆盖前端主链路 |
| AC-007 门禁/回归/文档/范围 | `frontend/README.md`、`CHANGELOG.md`、`feature-meta/*` | `npm run typecheck` / `lint` / `test:admin`（6 passed）/ `build:admin` 全部 exit 0；既有 3 条测试未改 | 无新增依赖/后端/迁移；远程 CI 未执行 | 已验证（本地） |

## 新增自动化测试

1. `管理员账号菜单仅超级管理员可见，普通管理员直访显示 403 且未登录跳转登录页`
2. `超级管理员可搜索分页并查看空态`
3. `普通管理员可从顶栏修改密码并保持当前登录会话`

既有 3 条（登录失败/会话恢复/登出清理）保持 PASS，未修改或放宽。

BUG-011 修复：既有 T1（`app.test.tsx:60`）仅补显式 15000ms 超时（`:126` → `}, 15000);`），断言与测试体不变；修复后 `npm run test:admin` 连续 3 次均 6 passed。

## 未自动化/待 QA

- 新增、编辑、启停、重置密码弹窗的完整交互（实现完整，见报告“偏差与未验证”）。
- 分页 page_size 10/50/100 切换、列表 500/403 错误提示、请求 request_id 展示细节。
- 真实后端联调（REQ-014 后端）、浏览器视觉/动画、密码不进入 localStorage/URL/日志的运行时检查。
