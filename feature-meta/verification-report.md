# REQ-015 验证报告（Dev 自验 / Handoff）

## 结论

REQ-015 管理员账号管理前端与顶栏修改密码已实现，覆盖 AC-001/AC-002/AC-006 的可自动化主链路与 AC-003/AC-004/AC-005 的完整实现面。前端四条门禁全部 exit 0，`npm run test:admin` 为 **6 passed / 0 failed**（既有 3 + 新增 3，≤3 预算，既有测试未修改）。T2 为稳定性缩减为列表/搜索/分页/空态；新增/编辑/启停/重置密码弹窗实现完整但未纳入自动化，留待 QA/BA 手工验收。未新增依赖、未改后端/迁移、未改 `package.json`/`package-lock.json`。

## 分支与提交

- 分支：`feature/REQ-015`（基线 `develop @ 27fba04`，BA 分配提交 `c1e628c`）
- 实现：`32935bb` `[Dev] 实现管理员账号管理与修改密码前端 (关联: REQ-015)`，14 files，+1263 −13
- 文档：`67e05be` `[Dev] 补充管理员账号前端与修改密码文档 (关联: REQ-015)`，2 files，+14 −4
- `feature-meta` 本文件所在提交为记录提交；最终 HEAD 以 `git log -1` 为准
- 无后端/迁移/依赖改动；`git diff 27fba04 -- backend crates frontend/package.json frontend/package-lock.json` 为空（BA `feature-meta/manifest.json` 分配提交不在 Dev 改动内）

## 快速门禁（实际执行，worktree `frontend/`）

| 命令 | exit | 结果 |
|------|------|------|
| `npm run typecheck` | 0 | 无 TS 错误 |
| `npm run lint` | 0 | 0 warning（`--max-warnings=0`） |
| `npm run test:admin` | 0 | **6 passed / 0 failed**（约 26s） |
| `npm run build:admin` | 0 | Vite 构建成功（chunk >500kB 警告为既有 AntD 体积提示） |

环境：Windows；`frontend/node_modules` 由 `npm ci` 安装（未提交、未修改 lockfile）。

## 自动化测试（新增 3 条，全部 PASS）

1. `管理员账号菜单仅超级管理员可见，普通管理员直访显示 403 且未登录跳转登录页`
   - 普通 admin：无「管理员账号」menu item；深链显示「仅超级管理员可访问」；fetch 无 `/admin-users`；未登录重定向 `/login`；super_admin 菜单点击进入并发起 `page=1&page_size=20`。
2. `超级管理员可搜索分页并查看空态`
   - 首请求 URL、角色/状态/时间列、无 `password_hash`；翻页 `page=2`；关键字 `ali` 带 `keyword` 且 `page=1`；无结果空态「暂无管理员账号」。
3. `普通管理员可从顶栏修改密码并保持当前登录会话`
   - 普通 admin 可见「修改密码」、不可见管理员账号；三字段掩码；new=current 与 confirm 不一致被前端拦截且不发请求；合法提交 `{current_password,new_password}` 204 后提示、保持 token、无 logout。

既有 3 条（登录失败、未登录守卫/会话恢复、登出清理）保持原样 PASS。

## 实现摘要

- 路由/权限：`NavigationItem.superAdminOnly` + `AdminLayout` 按 `user.role === 'super_admin'` 过滤菜单；新增 `RequireSuperAdmin`（403 Result「仅超级管理员可访问」，不挂载列表页故不发列表请求）；未登录仍由 `RequireAuth` 跳 `/login`。
- API：`api/admin-users.ts`（list/create/update/reset，路径 `/api/admin/v1/admin-users`）；`api/auth.ts` 增加 `updated_at?` 与 `changePasswordRequest`；`app/feedback.ts` 抽出 `describeApiError` 复用 message/code/request_id，`showApiError` 行为不变。
- 页面：`AdminUsersPage` 服务端分页（默认 1/20，页大小 10/20/50/100，搜索去空格回第 1 页）、列 username/email/display_name/role/status/created_at/updated_at、加载/空态/错误 Alert；创建/编辑共用 `AdminUserFormModal`（username 3-64 `[A-Za-z0-9._-]`、email 形状、display_name 非空 ≤64、password ≥8、role 必选；编辑只发变更字段）；`Popconfirm` 启停；`ResetPasswordModal`（≥8、两次一致、他人行才提供）；当前用户自己行 role/status 禁用且无停用/重置动作。
- 修改密码：`ChangePasswordModal` 三字段，new≥8、new≠current、confirm 一致；`POST /auth/change-password` 成功 204 关闭/提示/保持当前会话；401 走既有全局清理。
- 安全：密码仅存在于弹窗表单 state，提交后重置/销毁；不写 localStorage/URL/console；未新增依赖。

## 偏差、风险与未验证项

- **T2 缩减（P2）**：按 Planner/BA 指示，为避免 AntD Modal/Portal 长链路不稳定，T2 仅覆盖列表/搜索/分页/空态；新增、编辑、启停、重置密码弹窗虽有完整实现，但未纳入自动化，需 QA/BA 手工验收（重点：409 错误保输入、self role/status 禁用、self 无停用/重置、204 关闭与密码不落盘）。
- **未自动化**：page_size 10/50/100 切换请求、列表 500/403 错误 Alert 的 request_id 展示、真实后端联调、真实浏览器布局/动画。
- **环境**：Vitest 运行时 AntD 输出 `window.getComputedStyle pseudo-elements` 提示（jsdom 局限，非测试失败）；T2/T3 设置 10s/15s 超时以覆盖 AntD 异步渲染，非放宽断言。
- 未执行远程 CI；未修改后端/迁移/依赖；未在真实浏览器截图验证。

## BUG-011 修复（P2 测试超时脆性）

- BUG：`BA/bugs/BUG-011-frontend-test-cost-signal` — 既有 T1 登录测试无显式 timeout，Vitest 默认 5000ms，post-merge 5 次运行 2 次超时（5379/5176ms，通过时 4971ms）。
- 方案（Planner 决策 `9b79200d`）：仅给 T1 加显式 15000ms 超时，不改断言/测试体/其他测试/mock/vite 配置/产品代码。
- 代码改动：`frontend/apps/admin/src/test/app.test.tsx:126` `});` → `}, 15000);`（1 file，+1 −1，无其他改动）。
- 门禁（worktree `frontend/`，2026-12-24）：
  - `npm run test:admin` 连续 3 次：全部 exit 0，每次 **6 passed / 0 failed**；Duration 26.38s / 26.55s / 26.59s。
  - `npm run typecheck` exit 0；`npm run lint` exit 0（`--max-warnings=0`）。
- 日志：`.local/bug011/run{1,2,3}.log`、`typecheck.log`、`lint.log`（未提交）。
- 状态：修复完成，待 QA 复验后由 BA 关闭 BUG-011；不改任何断言，超时 fail-closed。
- 修复提交：本文件所在提交（`[Dev] 修复 REQ-015 T1 测试超时 (关联: REQ-015 / BUG-011)`）；最终 HEAD 以 `git log -1` 为准。
