# REQ-005 验证报告（Dev 自验 / Handoff）

## 结论

REQ-005 前端骨架与登录闭环已实现，AC-001~AC-005 的实现面均完成。依赖安装、TypeScript、ESLint、Vitest、生产构建、Vite preview、静态边界检查全部通过；隔离 PostgreSQL + 真实后端 + Vite 代理的认证 API smoke 全部符合契约。新增自动化测试 3 条（预算 ≤3）。未做真实浏览器 UI E2E，列为 QA 待验证项。

## 环境

- 分支：`feature/REQ-005`；基线 `develop @ 7e7c1eb`，BA 分配提交 `0e42e8c`
- 工作目录：`E:\Work\Anchnet_Project\Rust\model-ferry\feature-REQ-005`（git 仓库根即本 worktree）
- 工具链：Node v24.11.0、npm 11.6.2；Windows
- 包管理器：npm workspaces（lockfileVersion 3，`frontend/package-lock.json`）
- 真实联调隔离环境：PostgreSQL 17.10 端口 **55496**，后端 `127.0.0.1:18085`，Vite `127.0.0.1:5173`；数据放 `.aw/tmp/REQ-005/dev-pg`，验证后停止并删除
- 真实库 `model-ferry`：**未连接、未读写**；未使用 `.aw/local/dev.env`
- 联调后端二进制：复用仓库主目录的 `code/target/debug/mf-admin.exe`（只读执行；本 worktree 后端零改动，未重新编译）

## 提交与改动范围

| 提交 | 内容 |
|------|------|
| `bf76cf3` | `[Dev] 搭建 admin 前端骨架与登录闭环 (关联: REQ-005)`：frontend 全部源码、workspace/锁文件、配置、测试、README、CHANGELOG，删除 `.gitkeep`；40 files，+8203 |
| 本文件所在提交 | `[Dev] 记录 REQ-005 追溯矩阵与自验报告 (关联: REQ-005)`：feature-meta |

相对 `develop @ 7e7c1eb` 的改动仅限 `frontend/**`、`CHANGELOG.md`、`feature-meta/**`；`backend/`、`crates/`、`gateway/`、迁移与后端配置零改动。

## 包管理器与依赖

- `pnpm` 优先尝试失败：`corepack pnpm --version` 报告缺失 `C:\Users\Alex\AppData\Local\node\corepack\v1\pnpm\12.30.1\bin\pnpm.cjs`（corepack 缓存损坏）。按任务卡回退 **npm workspaces**，提交 `package-lock.json`，偏离已记录。
- 初次 `npm install` 成功（329 packages，约 1 分钟）；随后把 `jsdom` 从 31.3.0 降到 **27.4.0**，消除对 Node 24.11 不满足的 engine 警告。
- 最终 `npm ci --no-audit --no-fund`：**exit 0**，344 packages，47 秒，锁文件可复现。`npm ci` 仅出现 ESLint 9.39.5 上游 deprecated 提示，无安装失败。
- 关键实际版本：React/React DOM 19.3.1、TypeScript 5.9.3、Vite 7.3.8、`@vitejs/plugin-react` 5.2.0、Ant Design 5.29.3、`@ant-design/icons` 5.6.1、`@ant-design/v5-patch-for-react-19` 1.0.3、`react-router-dom` 6.30.6、`@tanstack/react-query` 5.108.9、dayjs 1.11.23、Vitest 4.1.12、jsdom 27.4.0、Testing Library React 16.3.3、ESLint 9.39.5、typescript-eslint 8.77.0、eslint-plugin-react-hooks 7.1.1。
- React 19 与 AntD 5 通过官方 v5 patch 兼容；测试与构建均无兼容报错。

## 快速门禁（`frontend/`，clean install 后实际执行）

| 命令 | exit | 结果 |
|------|------|------|
| `npm ci --no-audit --no-fund` | 0 | 344 packages，47s；锁文件可复现 |
| `npm run typecheck` | 0 | `tsc --noEmit` 无输出错误 |
| `npm run lint` | 0 | ESLint `--max-warnings=0`，0 warning/error |
| `npm run test:admin` | 0 | **1 test file，3 tests passed / 0 failed**，约 13s |
| `npm run build:admin` | 0 | `tsc --noEmit` + Vite build 成功 |
| `git diff --check` | 0 | 无空白错误 |

构建产物（`apps/admin/dist/`）：

| 文件 | 大小 |
|------|------|
| `index.html` | 464 B |
| `assets/index-CqnUO8iQ.css` | 10.50 kB（gzip 3.00 kB） |
| `assets/index-CywHqMUV.js` | 923.78 kB（gzip 295.14 kB） |

Vite 输出“chunk > 500 kB”提示，但构建 exit 0；AntD + React 主包体积较大，本 REQ 未设 bundle 预算。

## 自动化测试（新增 3 条，预算内）

1. **登录失败与成功**：mock `fetch` 先返回 401 `invalid_credentials`（含 request_id），断言后端 message、错误码、request ID 可见，按钮恢复可用且未写 token；再用正确密码返回 200，断言 `mf_admin_token` 写入、Dashboard 欢迎语与“运营管理端建设中”渲染。
2. **守卫与会话恢复**：无 token 访问 `/` 时重定向 `/login` 且 `fetch` 调用为 0；设置 token 后访问 `/login`，断言调用 `GET /api/admin/v1/auth/me`、Authorization 为 `Bearer token-restored`，用户信息恢复并进入首页。
3. **登出清理**：预置 React Query 缓存，点击头像菜单 → 退出登录，断言 `POST /api/admin/v1/auth/logout` 携带 Bearer，token 删除、QueryClient query/mutation 缓存均为空、回到登录页。

测试在 `fetch` 边界 mock，未 mock AuthContext、React Router 或 React Query；无 snapshot-only、固定 sleep。测试命令：`npm run test:admin`（等价 `npm run test --workspace @model-ferry/admin`）。

## 真实后端 + Vite 代理联调（隔离环境，PASS）

证据：`.aw/tmp/REQ-005/dev-logs/real-integration.txt`；使用任务卡测试 seed（仅隔离库），未接触真实库。

```text
backend_readyz=200
vite_root_status=200
vite_root_title=True
bad_login_http=401 body={"error":{"code":"invalid_credentials","message":"invalid credentials","request_id":"52f54af8-380d-4128-a09b-f780f6005226"}}
good_login_http=200 token_type=Bearer expires_in=28800 username=admin email=Admin@Example.com display_name=admin token_segments=3
me_http=200 username=admin email=Admin@Example.com role=admin status=active
logout_http=204 body_length=0
me_after_logout_http=401 body={"error":{"code":"unauthorized","message":"authentication required","request_id":"8ff72796-8a82-41ea-94ee-c5c336cb14b3"}}
isolated_admin_users=1
```

- 验证路径全部经 Vite dev `/api` 代理，覆盖 Vite 代理配置与真实 `login`/`me`/`logout` 契约。
- 后端错误 message 本次为英文（如 `invalid credentials`）；前端按要求原样展示后端 message，不硬编码文案。
- 未记录 token、密码或 JWT secret。

## 构建预览 smoke（PASS）

`npm run preview:admin` 后 HTTP 实测，证据 `.aw/tmp/REQ-005/dev-logs/preview-smoke.log`：

```text
home_status=200
login_status=200
title_present=True
asset_path=/assets/index-CywHqMUV.js
asset_status=200
asset_bytes=923780
```

验证后 Vite preview 已停止，4173/5173/55496/18085 无残留监听。

## 静态检查 / 规范

- `apps/admin/src`：`console.log`/`console.debug`/`debugger`/TODO/FIXME/XXX/`any` 均 0 命中；`packages/` 同样 0 命中。
- `packages/`：`/api/admin`、`auth/login`、`auth/logout`、admin 业务词 0 命中；认证 API 只在 `apps/admin/src/api/auth.ts`。
- `git status --short -- backend crates gateway backend/migrations` 为空。
- `git check-ignore` 确认 `frontend/node_modules`、`frontend/apps/admin/dist` 被 `.gitignore` 排除。
- 测试文件 `^it\(` 计数 = **3**，符合预算。
- 新代码无解释性注释、无 TODO/FIXME、无调试输出；ESLint flat config 开启 typescript-eslint、react-hooks、`no-console`、`no-debugger`、未用变量与 `no-explicit-any`。

## 偏离 / 需要知晓点

1. **pnpm → npm workspaces**：corepack 内置 pnpm shim 缺失，按任务卡允许回退；提交 `package-lock.json`，README 明确使用 npm workspaces。
2. **未单独建 `packages/config`**：任务卡与设计摘要允许 config 并入根配置；共享 `tsconfig.base.json` + 根 `eslint.config.js` 已生效。
3. **额外根脚本**：增加 `preview:admin` 便于生产构建 smoke；增加 `test` 作为 `test:admin` 别名，不改变验收要求的四个根脚本。
4. **React 19 + AntD 5**：使用官方 `@ant-design/v5-patch-for-react-19` 1.0.3，未升级 AntD 6。
5. **真实联调 API 响应为英文 message**：前端按契约原样展示，测试使用中文样例验证显示逻辑，不做错误文案映射。
6. **Vite 构建 chunk 警告**：主 JS 923.78 kB 超过默认 500 kB 阈值，构建成功；本 REQ 无性能/bundle 预算，后续可拆包。

## 未验证项 / 风险

1. **真实浏览器 UI E2E 未执行**：本机未使用 Playwright。菜单逐项点击、Sider 折叠动画、用户下拉/键盘操作、刷新后 404、无效 token 刷新、登出接口失败或无网络时的 UI 通知未在浏览器中人工点验；建议 QA 按 TC-003、TC-004 手工覆盖。组件测试已覆盖 `fetch` 边界的登录成功/失败、守卫、会话恢复与登出清理。
2. **`/auth/me` 401 的前端 UI 自动登出未单测**：实现中 `shared-http` 对带 token 的 401 调用统一 `onUnauthorized`，AuthContext 清理 token/user/QueryClient；真实 API 已证 logout 后 `/me` 401，但 UI 渲染未做浏览器 E2E。
3. **登出接口失败分支未自动化**：代码在 catch 中先 `resetSession()` 再抛错，AdminLayout `finally` 导航 `/login` 并通知；测试预算 ≤3，只自动测成功 204 路径。建议 QA 停后端后点“退出登录”手工验证。
4. **后端既有 Rust 测试未重跑**：本 REQ 后端零改动；跑 `cargo test --workspace` 交 QA/CI。真实联调复用主目录已构建二进制，未在本 worktree 重新编译，二进制与 `7e7c1eb` 的精确来源未做校验。
5. **布局与视觉无真实浏览器截图**：本次只做组件渲染与静态核对；响应式样式、AntD 主题细节需 QA 目视确认。
6. **工具链上游提示**：`npm ci` 提示 ESLint 9.39.5 已 deprecated；当前 lint 正常通过，后续可在独立升级任务评估 ESLint 10。
7. **CI/容器未涉及**：本 REQ 不要求前端 CI、Docker；远程 Linux 构建未验证。

## Handoff

- 状态：**开发完成（待 QA Pre-merge）**；未 push、未 merge、未改 BA 文档或 claim，未触碰其他 worktree，未运行 msg/watch/claim。
- 分支：`feature/REQ-005`；实现提交 `bf76cf3`；feature-meta 由本文件所在提交记录，最终 HEAD 以 `git log -1` 为准。
- 必读入口：`frontend/README.md`、`frontend/package.json`、`frontend/apps/admin/src/app/{router,providers,navigation}.tsx`、`auth/AuthContext.tsx`、`pages/LoginPage.tsx`、`layouts/AdminLayout.tsx`、`api/{auth,http}.ts`、`packages/shared-http/src/index.ts`、`apps/admin/src/test/app.test.tsx`。
- 快速门禁命令（`frontend/`）：`npm ci` → `npm run typecheck` → `npm run lint` → `npm run test:admin` → `npm run build:admin`。
- 建议 QA 重点：TC-001 可复现安装/构建、TC-002 登录错误/成功 + 刷新 `/me`、TC-003 登出成功/失败与 401、TC-004 8 菜单/折叠/用户下拉/Dashboard/404 手工、TC-005 shared 边界与 env/代理、TC-006 文档/diff/后端回归。
- 证据日志：`.aw/tmp/REQ-005/dev-logs/`；隔离联调 PostgreSQL 已停止，`.aw/tmp/REQ-005/dev-pg` 已删除；无残留 mf-admin/Vite/测试 PostgreSQL 进程与端口。
