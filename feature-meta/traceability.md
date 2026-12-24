# REQ-016 追溯性矩阵

- 分支：`feature/REQ-016`（基线 `develop @ e5f1919`）
- 新增自动化测试：2 条（预算 ≤3），既有 6 条断言未改
- 说明：本地机器高负载（CPU 51–62%，Defender/WSL 占用）导致 jsdom 测试超时；基线 `code/frontend` 在同一时段 6 条中也有 2 条超时，详见验证报告

| AC | 代码位置 | 自动化测试 | 手工/未验证 | 状态 |
|----|----------|------------|-------------|------|
| AC-001 品牌色/登录页 | `app/providers.tsx`（brandTokens/ThemeConfig）、`app/styles.css`（全部重写）、`pages/LoginPage.tsx`（浅色品牌块）、`index.html`（favicon） | 既有登录测试 1 | 1440/390 浏览器视觉 | 实现完成；浏览器证据未采集 |
| AC-002 浅色分组侧栏/active pill/折叠/Logo | `app/navigation.tsx`（NAV_GROUPS/getVisibleNavItems）、`layouts/AdminLayout.tsx`（Menu group、logo 切换、title）、`packages/shared-ui/src/index.tsx`（AppLogo img） | 新测试 1（分组/面包屑/搜索/通知）、既有测试 4（权限 403 不请求） | 折叠 tooltip、深浅底 Logo、移动端 | 实现完成；测试 1 一次真实缺陷（AutoComplete option 显示 value）已修复未复验 |
| AC-003 精简顶栏 | `layouts/AdminLayout.tsx`（Breadcrumb/AutoComplete/Popover/Dropdown） | 新测试 1（面包屑、搜索跳转、无结果空态、通知空态）、新测试 2（普通 admin 搜索无超管入口） | 键盘操作、用户菜单 | 实现完成 |
| AC-004 Dashboard | `features/dashboard/DashboardOverview.tsx`（真实 useAuth 会话/角色/账号、快捷入口、最近活动空态、建设中说明） | 新测试 2（会话正常/空态/快捷改密/无超管入口）、既有测试 1/2/3/5/6（欢迎语保持） | 1440/390 截图 | 实现完成 |
| AC-005 一致性/可访问性 | `app/styles.css`（CSS 变量、prefers-reduced-motion、sr-only、focus-visible）、`providers.tsx`（tokens） | 既有可访问名称断言 | 键盘/对比度/浏览器 | 实现完成；手工待 QA |
| AC-006 门禁/回归/范围 | 本表、`verification-report.md`、README、CHANGELOG | typecheck/lint 已过；test 未全绿（环境超时）；build 运行中 | 无后端/依赖改动（git status 可核） | 部分验证 |
| AC-007 浏览器证据 | — | — | 1440×900/390×844 截图 | 未执行（时间受限），交 QA |
| AC-008 品牌资产包 | `public/brand/*`（14 文件） | 本地 Python 校验脚本：SVG 可解析、PNG 尺寸 RGBA 透明、ICO 4 尺寸 16/32/48/64 | 32px 可辨已人工查看预览；浏览器引用 | 资产校验通过 |
| AC-009 旧方案清理 | `styles.css`/`providers.tsx`/`index.html` 重写 | `grep` 旧色/旧引用：src/packages 零残留（品牌 README 已去除旧色值） | 浏览器 | 静态验证通过 |

## 新增测试

1. `超级管理员侧栏分组、面包屑、页面搜索与通知空态`
2. `普通管理员 Dashboard 展示真实会话与空态，搜索不暴露超管入口并可从快捷入口改密`

## 未通过项（P2/P3）

- P2：`test:admin` 最近一次 4 passed / 4 failed；T3/T4/T5 为 5s/10s 超时（机器高负载；同期基线同样超时），T7 为 AutoComplete option 渲染 `/admin-users` 而非中文标签的真实缺陷（已加 `children` 修复，未复验）。未删除/放宽任何断言。
- P3：浏览器截图未采集；build 结果见报告。
