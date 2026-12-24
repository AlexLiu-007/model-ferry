# Model Ferry / 模渡 品牌资产与使用规范

Model Ferry（中文名 **模渡**）的视觉核心是**蓝色波浪 M**：两条连续的波峰与波谷表现模型请求在路由之间的流转、连接与跨越，下方的海军蓝尾迹表现「摆渡」与稳定抵达。图形保留抽象与留白，不含任何装饰性星星，确保 32×32 仍可辨识。

## 品牌色

| 名称 | 色值 | 用途 |
|------|------|------|
| 科技蓝（主色） | `#1677E8` | 主按钮、链接、选中态、品牌图标主体 |
| 浅蓝（辅助色） | `#36C5F0` | 图标渐变起点、轻量强调、装饰光斑 |
| 海军蓝（深色/文字） | `#102B50` | 标题/正文文字、深色背景、图标尾迹 |
| 白色（背景） | `#FFFFFF` | 页面与卡片背景、深色底字标 |

界面中性色（派生）：页面底 `#F5F9FD`、次级文字 `#5B6B82`、低对比边框 `#E3ECF7`、轻阴影 `rgba(16,43,80,0.08)`。品牌蓝渐变仅允许 `#1677E8 → #36C5F0`，且只用于 Logo、登录品牌块、Dashboard Hero 等小面积区域。

## 文件清单

| 文件 | 说明 |
|------|------|
| `logo-icon.svg` | 标准图标：透明底、蓝色波浪 M + 海军蓝尾迹，无星星 |
| `logo-lockup-light.svg` | 浅色背景横版锁定：图标 + Model Ferry + 模渡（海军蓝字） |
| `logo-lockup-dark.svg` | 深色背景横版锁定：图标 + 白色 Model Ferry + 浅蓝模渡 |
| `logo-mono.svg` | 单色锁定版：图标与字标均使用 `currentColor`（内联到页面时随文字颜色） |
| `logo-mono-black.svg` | 纯黑图标，单色印刷/浮雕/单色屏幕场景 |
| `logo-mono-white.svg` | 纯白图标，深色或彩色底单色场景 |
| `favicon.svg` | 浏览器 SVG favicon（透明底） |
| `favicon.ico` | 多尺寸 ICO（16/32/48/64），兜底浏览器与旧环境 |
| `logo-icon-32.png` ～ `logo-icon-512.png` | 透明背景 PNG 图标，尺寸分别为 32/64/128/256/512 |

`favicon.svg` 与 `logo-icon.svg` 使用同一图形；PNG 与 ICO 由同一矢量几何栅格化，边缘与渐变一致。

## 使用规范

- **最小尺寸**：图标不小于 **32×32 px**；横版锁定建议不小于 120×32 px（数字界面推荐 132×36 px 以上）。低于最小尺寸时只使用图标，不使用横版字标。
- **安全留白（clearspace）**：图形四周至少保留图标高度的 **25%**（32px 图标即 8px）不留任何文字、边框或其他图形。
- **浅色底**：使用 `logo-lockup-light.svg` 或 `logo-icon.svg`；界面主色背景请用浅色/白色底。
- **深色底**：使用 `logo-lockup-dark.svg`；图标可用 `logo-icon.svg` 或 `logo-mono-white.svg`，禁止使用浅色锁定版。
- **单色/黑白**：单色印刷用 `logo-mono-black.svg`；深色单色反白用 `logo-mono-white.svg`；需要跟随页面文字颜色时内联 `logo-mono.svg`（`currentColor`）。
- **替代文本**：`<img>` 使用 `alt="Model Ferry 模渡"`；内联 SVG 使用 `role="img"` + `aria-label="Model Ferry 模渡"`。

## 禁止事项

- 禁止添加星星、光点、描边、阴影、外发光等参考图除外装饰；波浪 M 不得被拆分或重绘为普通字母。
- 禁止拉伸、压缩、旋转、倾斜、裁切图形或锁定版；必须保持原始纵横比。
- 禁止改变品牌色（尤其不得改回旧的 Indigo/金色方案或任意低对比颜色）。
- 禁止在低对比、复杂照片或高饱和渐变大面积背景上直接放置 Logo；深底用深色适配版，浅底用浅色适配版。
- 禁止把 PNG 图标放大到超过原生分辨率后作为主视觉，禁止使用参考图 `reference-logo.jpg` 作为生产 Logo。
- 禁止把字标单独拆出使用；字标必须与图标作为锁定版共同出现（除正方形/折叠图标场景）。

## 应用位置

管理端 `frontend/apps/admin` 中：登录页品牌块使用 `logo-lockup-light.svg`；侧栏展开态使用浅色锁定版、折叠态使用 `logo-icon.svg`；`index.html` 挂载 `favicon.svg`/`favicon.ico` 与 `logo-icon-128.png` 作为 Apple Touch Icon。未经设计确认不要在业务页面重复堆叠 Logo。
