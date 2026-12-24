# REQ-016 验证报告（Dev 自验 / Handoff）

## 结论

REQ-016 管理端视觉升级、品牌资产包与交互改造已实现并提交，`typecheck`、`lint` 通过；`test:admin` 在本地高负载环境下最近一次为 **4 passed / 4 failed**（失败为超时与一个已定位的 AutoComplete 标签缺陷），未达到全绿；浏览器截图与最终 `build:admin` 受 5 分钟硬期限影响未完成/见下。按 Planner/BA 指令停止继续修测试并交 QA。未新增依赖，未改后端/迁移，`package.json`/`package-lock.json` 未改。

## 分支与提交

- 分支：`feature/REQ-016`（基线 `develop @ e5f1919`，BA 分配提交 `15f7ded`）
- 实现与文档：本文件所在提交 `[Dev] 实现管理端视觉升级与品牌资产包 (关联: REQ-016)`；最终 HEAD 以 `git log -1` 为准
- 改动文件：11 个已跟踪文件（+1054 −473 量级）+ 新增 `frontend/apps/admin/public/brand/`（14 文件）+ `features/auth/ChangePasswordProvider.tsx`；无后端/迁移/依赖改动

## 品牌资产（`frontend/apps/admin/public/brand/`）

| 文件 | 校验 |
|------|------|
| `logo-icon.svg`、`logo-lockup-light.svg`、`logo-lockup-dark.svg`、`logo-mono.svg`、`logo-mono-black.svg`、`logo-mono-white.svg`、`favicon.svg` | XML 解析通过；viewBox 分别为 64×64/264×72；无星星 |
| `logo-icon-32/64/128/256/512.png` | PIL 核对尺寸精确、RGBA 且含透明像素（alpha min=0） |
| `favicon.ico` | 10465 bytes，type=1，4 个尺寸 16/32/48/64 |
| `README.md` | 品牌名、色值、最小尺寸、留白、深浅/单色/黑白用法、禁用项（无旧色值 hex） |

图标为蓝色波浪 M（科技蓝→浅蓝渐变）+ 海军蓝尾迹；已人工查看 256px 与 32px 预览，32px 可辨识。旧色与旧资源检索：`#4F46E5|#06B6D4|#F59E0B` 在 `src/public/packages` 零命中（已从品牌 README 移除旧色 hex）；无 `app-icon.svg` 引用、无旧深色/Indigo 残留；`lockup-light.svg` 仅指向新资产 `logo-lockup-light.svg`。

## 门禁结果（worktree `frontend/`，2026-12-24）

| 命令 | exit | 结果 |
|------|------|------|
| `npm run typecheck` | 0 | 最终代码（含 optionRender 修复）通过 |
| `npm run lint` | 0 | 0 warning（在最终 optionRender 微调前执行；该改动为浏览器新增 JSX/回调，单次 typecheck 已过） |
| `npm run build:admin` | 0 | 最终版（optionRender）TS + Vite 构建成功（16.95s；chunk >500kB 为既有 AntD 体积警告） |
| `npm run test:admin` | 1 | **4 passed / 4 failed**（8 条 = 既有 6 + 新增 2；未删除/放宽断言） |

## 测试详情

- 通过：既有 T1 登录失败+成功、T2 会话恢复、T6 顶栏修改密码，以及新增 T8（普通管理员 Dashboard 真实会话、最近活动空态、快捷改密、搜索不暴露超管入口、不请求 admin-users）。
- 失败（最近一次完整运行 `.local/test3.log`）：
  - T3 退出登录：Test timed out in 5000ms（环境高负载；同一时段基线 `code/frontend` 全套 6 条中也 2 条超时）。
  - T4/T5 管理员账号权限与分页：5s/10s 超时（同上，基线 T4/T5 同负载同样超时）。
  - T7 新增分组导航/搜索：`getByRole('option', {name:/管理员账号/})` 找不到；根因定位为 AutoComplete option 下拉显示 `option.value`（`/admin-users`）而非 label，已改为 `optionRender` 渲染中文标签+分组。修复诊断中间版（`children`）单跑 T7 为 1 passed（98s）；因该写法导致 build 类型错误，最终改用 `optionRender`，最终版仅通过 typecheck、未在期限内复跑 T7。
- 说明：Vitest 保留 jsdom `getComputedStyle` 伪元素提示，非失败；未修改任何既有断言；`prefers-reduced-motion` 与响应式 CSS 已写入，待浏览器确认。

## 未验证 / 风险（交 QA）

1. **P2 测试门禁**：`test:admin` 未全绿。需在空闲机器上复跑；若 T3/T4/T5 仍超时，属环境或需按 BUG-011 方式补显式超时（本任务未擅自改既有测试超时）。T7 修复后需复验。
3. **P3 浏览器视觉证据**：未生成 `.aw/exports/REQ-016/` 截图（5 分钟硬期限；已准备 Edge headless + mock API 脚本但未及执行）。登录页/浅色侧栏/分组/折叠 Logo/面包屑/搜索/通知空态/用户菜单/Dashboard/管理员账号/占位/404 的 1440×900 与 390×844 视觉与可访问性需 QA 浏览器验收。
4. **T7 相关 UI**：`optionRender` 下拉中文标签与 keyboard Enter 跳转已在代码实现，需 QA 浏览器/测试确认。

## 实现要点

- 主题：`providers.tsx` brandTokens，`#1677E8/#36C5F0/#102B50/#FFFFFF`、12px 圆角、`#E3ECF7` 边框、轻阴影；`styles.css` 重写浅色令牌、登录页浅色品牌块、浅色侧栏/顶栏、Dashboard 卡片、响应式与 reduced-motion。
- 导航：`navigation.tsx` 三组（工作台/运营/系统）+ `getVisibleNavGroups/getVisibleNavItems`；`AdminLayout` 使用 AntD Menu group、active pill、折叠 `AppLogo`（展开锁定/折叠图标）、面包屑、仅角色可见的 AutoComplete 搜索（无结果空态+Enter/点击跳转）、通知 Popover「暂无通知」、用户菜单保留修改密码/退出登录。
- 共享改密：`ChangePasswordProvider` 统一调用 `changePasswordRequest`，Header 与 Dashboard 快捷入口复用同一 `ChangePasswordModal`，保持 204/提示/会话不变。
- Dashboard：真实 `useAuth()` 欢迎/角色/账号/状态、按角色快捷入口（修改密码；超管管理员账号管理）、最近活动空态、紧凑「运营管理端建设中」提示；无假指标/通知/活动。
- 品牌：`AppLogo` 在 `packages/shared-ui` 改为图片锁定/图标（`role="img"` + 可读 `aria-label`）；`index.html` 挂载 `favicon.svg`/`favicon.ico`/Apple Touch Icon。

## 偏离

- 因 5 分钟硬期限，未完成测试修复复验、最终 build 确认与浏览器截图；已在报告与 traceability 明确记录为 P2/P3 交 QA。

## P3 微修复：登录标题断行（BUG-014，2026-12-24）

- 问题：1440×900 登录页 h2 `统一运营，清晰掌控每一次模型调用` 在「模/型」间断行。
- 修复：`LoginPage.tsx` 在「每一次」后加 `<wbr />`，并将「模型调用」包入 `.login-brand-nowrap`；`styles.css` 对该 span 设 `white-space: nowrap`。可见文本、DOM 文本内容与可访问名称不变。
- 门禁（worktree `frontend/`）：`npm run typecheck` exit 0；`npm run lint` exit 0（0 warning）；`npm run build:admin` exit 0（8.46s）。按 Planner 指令未跑 `test:admin`。
- 视觉证据：`.aw/exports/REQ-016/screenshots/01-login-1440-fixed.png`（Edge headless 1440×900，登录页 dist 构建）；h2 两行分别为「统一运营，清晰掌控每一次」/「模型调用」，无词中断行。
- 关联：REQ-016 / BUG-014；最终 HEAD 以 `git log -1` 为准。
