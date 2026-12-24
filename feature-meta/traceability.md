# REQ-005 追溯性矩阵

- 需求：REQ-005 admin 前端骨架 + 登录闭环
- 分支：`feature/REQ-005`（基线 `develop @ 7e7c1eb`，BA 分配提交 `0e42e8c`）
- 实现提交：`bf76cf3`（frontend、README、CHANGELOG；本文件所在提交记录 feature-meta，最终 HEAD 以 `git log -1` 为准）
- 新增自动化测试：3 条（预算 ≤3），全部 PASS；既有后端 Rust 测试未改动
- 验证环境：Node v24.11.0 / npm 11.6.2 / Windows；真实联调用隔离 PostgreSQL + 后端 `127.0.0.1:18085` + Vite `127.0.0.1:5173`

| AC | 代码位置 | 自动化测试 | 手工/异步验证 | 状态 |
|----|----------|------------|---------------|------|
| AC-001 工程可安装、类型检查、Lint、构建 | `frontend/package.json`（npm workspaces、根 scripts）、`frontend/package-lock.json`、`frontend/tsconfig.base.json`、`frontend/eslint.config.js`、`frontend/apps/admin/{package.json,tsconfig.json,vite.config.ts}`、`frontend/packages/*` | 实际执行 `npm ci`、`npm run typecheck`、`npm run lint`、`npm run build:admin`，全部 exit 0 | `apps/admin/dist/index.html` + CSS/JS assets 存在且非空；Vite preview 下 `/`、`/login` 与 JS asset 均 HTTP 200；`node_modules`、`dist` 被 `.gitignore` 排除 | 已验证（快速门禁）；QA 复验待执行 |
| AC-002 登录闭环与鉴权守卫 | `apps/admin/src/pages/LoginPage.tsx`、`auth/AuthContext.tsx`、`auth/auth-storage.ts`、`components/RouteGuards.tsx`、`api/auth.ts`、`api/http.ts`、`packages/shared-http/src/index.ts`、`app/feedback.ts`、`app/router.tsx` | 3 条 Vitest：①登录失败显示后端 `message`/`error.code`/`request_id`，按钮恢复，不写 token；随后成功写 `mf_admin_token` 并进入 Dashboard。②未登录访问 `/` 重定向 `/login` 且不发请求；已有 token 访问 `/login` 时以 Bearer 调 `/auth/me` 恢复并进入 `/`。③登出 POST 携带 Bearer，清 token/用户/QueryClient 缓存并回登录页 | 隔离后端 + Vite `/api` 代理真实 HTTP：错误密码 401 `invalid_credentials`；正确登录 200 + Bearer 三段 JWT + `expires_in=28800`；`/me` 200；`logout` 204；登出后 `/me` 401 `unauthorized`。真实浏览器点击/刷新 E2E 未执行 | 已验证（组件测试 + 真实 API/代理）；浏览器 E2E 待 QA |
| AC-003 主布局与 Dashboard 占位 | `apps/admin/src/layouts/AdminLayout.tsx`、`app/navigation.tsx`、`pages/{DashboardPage,PlaceholderPage,NotFoundPage}.tsx`、`features/dashboard/DashboardOverview.tsx`、`app/styles.css` | 登录成功用例渲染真实 `AdminLayout` 与 Dashboard，断言欢迎语和“运营管理端建设中”可见；未新增独立布局测试（测试预算 ≤3） | 静态核对：8 个菜单项、7 个占位路由、可折叠 Sider、顶栏用户信息 + 退出下拉、4 个 `--` Statistic 卡、404 路由；Vite preview 返回真实构建页面。未做浏览器逐项点击/折叠截图 | 部分验证（组件渲染 + 静态核对）；菜单交互/视觉待 QA TC-004 |
| AC-004 工程结构、规范与 shared 边界 | `apps/admin/src/{app,auth,api,layouts,pages,features,components}`、`packages/{shared-http,shared-ui,shared-utils}`、`eslint.config.js`、`apps/admin/.env.example`、`vite.config.ts` | `npm run lint`（typescript-eslint + react-hooks + no-console/no-debugger/no-explicit-any）0 warning/error；`npm run typecheck` PASS；源码扫描 0 命中调试输出/TODO/FIXME/`any`；`packages/` 0 命中 `/api/admin`、auth 端点或业务词 | `shared-http` 仅通用 fetch、`ApiError` 与 401 回调；auth API 只在 `apps/admin/src/api/auth.ts`；代理默认 `http://127.0.0.1:8080`，`VITE_PROXY_TARGET` 可覆盖；`VITE_API_BASE_URL` 默认空（同源） | 已验证（Lint/typecheck/静态边界）；QA 复验待执行 |
| AC-005 文档、CHANGELOG、后端零改动 | `frontend/README.md`（技术栈/目录/scripts/前后端启动/环境变量/构建/路由/测试）、`frontend/apps/admin/.env.example`、`CHANGELOG.md` Unreleased、`frontend/.gitignore`；删除 `frontend/.gitkeep` | 文档命令与实际 scripts 逐项核对；3 个 `it` 块确认测试预算 | `git diff develop...HEAD` 仅 frontend、CHANGELOG、feature-meta；未修改 backend/crates/gateway；Vite preview 与真实 API smoke PASS；未运行 `cargo test`（后端零改动，QA/CI 可选回归） | 已验证（本地）；后端回归与远程 CI 待 QA |

## 新增自动化测试清单（3 条，全部 PASS）

1. `frontend/apps/admin/src/test/app.test.tsx::登录失败提示后端错误，随后成功写入 token 并进入仪表盘`
2. `frontend/apps/admin/src/test/app.test.tsx::未登录守卫重定向登录页，已有 token 时通过 /auth/me 恢复并离开登录页`
3. `frontend/apps/admin/src/test/app.test.tsx::退出登录携带 Bearer 并清理 token、用户与查询缓存后回到登录页`

## 关键证据位置

- 快速门禁日志：`.aw/tmp/REQ-005/dev-logs/{install-ci,typecheck,lint,test,build,static-checks}.log`
- 构建预览证据：`.aw/tmp/REQ-005/dev-logs/preview-smoke.log`
- 真实后端 + Vite 代理证据：`.aw/tmp/REQ-005/dev-logs/real-integration.txt`
- 后端/Vite/PG 日志：`.aw/tmp/REQ-005/dev-logs/{backend-real,vite-real,pg-server}.{out,err}`（日志已脱敏检查，不含 token/密码/密钥）
- 依赖树：`.aw/tmp/REQ-005/dev-logs/npm-ls.log`
