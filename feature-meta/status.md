# REQ-015 状态

- 需求：REQ-015 管理员账号管理前端 + 修改密码
- 分支：`feature/REQ-015`（基线 `develop @ 27fba04`，worktree 起点含 BA 分配提交 `c1e628c`）
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 实现提交：`32935bb`（`[Dev] 实现管理员账号管理与修改密码前端 (关联: REQ-015)`，14 files，+1263 −13）
- 文档提交：`67e05be`（`[Dev] 补充管理员账号前端与修改密码文档 (关联: REQ-015)`，2 files，+14 −4）
- 最终 HEAD 以 `git log -1` 为准（本文件所在提交为 feature-meta 记录）
- 工具链：Node.js/npm workspaces；Vitest 4.1.12 / jsdom 27.4.0；Vite 7.3.8；项目已安装 `frontend/node_modules`（`npm ci`，未改 `package.json`/`package-lock.json`）
- 测试：`npm run test:admin` **6 passed / 0 failed**（既有 3 条未修改 + 新增 3 条）
- 门禁：`npm run typecheck`、`npm run lint`、`npm run test:admin`、`npm run build:admin` 全部 exit 0
- 功能：`/admin-users` 路由与菜单（仅 super_admin，403 不请求列表）、服务端分页/搜索/空态、新增/编辑/启停/重置密码弹窗、顶栏「修改密码」所有已登录管理员可用且保持会话；统一错误 `showApiError` 与 401 全局登出
- 范围：仅 `frontend/apps/admin` 与文档；未改后端/迁移/依赖
- 未验证/风险：新增/编辑/启停/重置密码、page_size 切换与真实后端联调未纳入自动化（T2 已缩减为列表/搜索/分页/空态，见报告），由 QA/BA 手工验收；真实浏览器视觉/动画、真实超管登录与密码落盘检查待 QA
