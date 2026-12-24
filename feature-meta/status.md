# REQ-005 状态

- 需求：REQ-005 admin 前端骨架 + 登录闭环
- 分支：`feature/REQ-005`
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 实现提交：`bf76cf3`（`[Dev] 搭建 admin 前端骨架与登录闭环 (关联: REQ-005)`）；feature-meta 由本文件所在提交记录，最终 HEAD 以 `git log -1` 为准。
- 包管理器/依赖：**npm workspaces**（pnpm corepack shim 损坏，按 D2 回退并提交 `package-lock.json`）；React 19.3.1、TypeScript 5.9.3、Vite 7.3.8、AntD 5.29.3 + v5 React 19 patch、React Router 6.30.6、React Query 5.108.9、Vitest 4.1.12。
- 工程结构：`frontend/apps/admin` + `packages/{shared-http,shared-ui,shared-utils}`；根 scripts `dev:admin/build:admin/typecheck/lint/test:admin`（另有 `preview:admin`、`test`）；ESLint flat config + 严格 `tsc`；`.gitkeep` 已删除。
- 功能：`/login`、AuthContext、`mf_admin_token`、`/auth/me` 会话恢复、受保护路由守卫、已登录 `/login` → `/`、统一 401；`AdminLayout` 8 项菜单 + 可折叠 Sider + 用户下拉退出；Dashboard 欢迎语 + 4 个 `--` Statistic 卡 + “运营管理端建设中”；7 个“开发中”占位路由与 404；登出无论成败清 token/user/QueryCache 并跳登录。
- 快速门禁：`npm ci`（exit 0，344 packages，47s）、`npm run typecheck`（0）、`npm run lint`（0，0 warning）、`npm run test:admin`（**3 passed / 0 failed**）、`npm run build:admin`（0）、`git diff --check`（0）。新增测试 3/3，符合预算 ≤3。
- 构建/预览：`apps/admin/dist/index.html` 464 B、CSS 10.50 kB、JS 923.78 kB（gzip 295.14 kB）；Vite preview 下 `/`、`/login`、JS asset 均 HTTP 200；Vite 提示 chunk >500 kB，非失败。
- 真实联调：隔离 PostgreSQL 17.10（55496）+ 真实后端（18085）+ Vite 代理（5173）PASS：错误登录 401 `invalid_credentials`、正确登录 200 Bearer JWT、`/me` 200、`logout` 204、登出后 `/me` 401；隔离库仅 1 个 seed 管理员。真实库未连接/未写入；临时库已停止并删除。
- 改动范围：仅 `frontend/`、`CHANGELOG.md`、`feature-meta/`；后端零改动，无新迁移/依赖；未 push/merge。
- 未验证/风险：真实浏览器 UI E2E 未跑（菜单折叠/下拉/404 刷新/无效 token/登出失败 UI 待 QA 手工）；`/auth/me` 401 与登出失败分支未单测（实现已覆盖，预算限制）；后端 `cargo test --workspace` 未重跑；ESLint 9 上游 deprecated 提示；Vite主包 >500 kB 警告。
- 证据与 Handoff：`feature-meta/verification-report.md`、`feature-meta/traceability.md`；日志在 `.aw/tmp/REQ-005/dev-logs/`。
