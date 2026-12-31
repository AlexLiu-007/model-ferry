# ModelFerry Frontend

ModelFerry 前端工作区，包含运营管理端（admin）与租户门户（portal）两个独立应用，共享 `shared-http`/`shared-ui`/`shared-utils`。admin 承载管理员登录与租户/用户/钱包等运营页面；portal 承载租户开放注册、成员邀请与租户登录。

## 技术栈

工作区使用 **npm workspaces** 管理，锁文件为 `package-lock.json`（lockfileVersion 3）。实际安装版本由锁文件固定：

| 分类 | 依赖 | 版本 |
|---|---|---|
| 界面 | React / React DOM | 19.3.1 |
| 语言 | TypeScript | 5.9.3 |
| 构建 | Vite / `@vitejs/plugin-react` | 7.3.8 / 5.2.0 |
| 组件 | Ant Design / `@ant-design/icons` | 5.29.3 / 5.6.1 |
| React 19 兼容 | `@ant-design/v5-patch-for-react-19` | 1.0.3 |
| 路由 | `react-router-dom` | 6.30.6 |
| 服务端状态 | `@tanstack/react-query` | 5.108.9 |
| 日期 | `dayjs` | 1.11.23 |
| 测试 | Vitest / jsdom / Testing Library | 4.1.12 / 27.4.0 / React 16.3.3 |
| 规范 | ESLint / typescript-eslint / react-hooks | 9.39.5 / 8.77.0 / 7.1.1 |

## 目录结构

```text
frontend/
├── package.json                     npm workspaces 与根脚本
├── package-lock.json                依赖锁文件
├── tsconfig.base.json               共享 TypeScript 严格配置
├── eslint.config.js                 ESLint flat config
├── apps/
│   ├── admin/                       运营管理端应用（端口 5173，token key `mf_admin_token`）
│   │   ├── .env.example             Vite 环境变量模板
│   │   ├── index.html
│   │   ├── vite.config.ts           开发代理、构建与 Vitest 配置
│   │   └── src/
│   │       ├── main.tsx
│   │       ├── api/                 HTTP 客户端接入与 auth 业务 API
│   │       ├── app/                 路由、导航、Provider、错误反馈、样式
│   │       ├── auth/                AuthContext、token 存储、useAuth
│   │       ├── components/          路由守卫与加载态
│   │       ├── features/            业务功能模块（dashboard 概览/用量 KPI、用量日志与账单报表、租户、用户、钱包与调账、充值审核、渠道与供应商/密钥池、模型管理（别名/能力/思考模式与多选推理强度/分组）与价格配置抽屉、路由目标独立页、计费项独立页与用量映射抽屉、管理员账号、审计日志、系统设置与配置版本、共享修改密码）
│   │       ├── layouts/             AdminLayout
│   │       ├── pages/               登录、仪表盘、占位页、404
│   │       ├── utils/               金额 micro-CNY 严格转换工具（money.ts：1 元 = 1,000,000 micro）与协议清单/中文标签（protocols.ts）
│   │       └── test/                Vitest setup 与组件测试
│   └── portal/                      租户门户应用（端口 5174，token key `mf_portal_token`）
│       ├── .env.example             Vite 环境变量模板
│       ├── index.html
│       ├── vite.config.ts           开发代理、构建与 Vitest 配置
│       └── src/
│           ├── main.tsx
│           ├── api/                 http、凭证信封、认证、成员邀请与充值订单 API
│           ├── app/                 路由、Provider、错误反馈、样式
│           ├── auth/                AuthContext、token 存储、useAuth
│           ├── components/          路由守卫与加载态
│           ├── layouts/             PortalLayout
│           ├── pages/               登录、注册（租户/成员邀请）、仪表盘（/usage，登录后默认）、个人中心（/profile）、模型广场（/models）、成员管理、充值、404
│           ├── utils/               金额 micro-CNY 严格转换工具（money.ts：1 元 = 1,000,000 micro）
│           └── test/                Vitest setup 与组件测试
└── packages/
    ├── shared-http/                 通用 fetch 封装与 ApiError
    ├── shared-ui/                   AppLogo、PageContainer、品牌主题与 QueryClient、ApiError 提示、ErrorBoundary/SkipLink/useDocumentTitle、UsageErrorPanel
    └── shared-utils/                展示名与数值格式化
```

- `shared-http` 只提供 baseURL、JSON、Bearer 注入、401 统一回调和错误归一化，不包含 admin 路径或业务端点。认证端点位于 `apps/admin/src/api/auth.ts`，管理员账号管理端点位于 `apps/admin/src/api/admin-users.ts`。`shared-ui` 与 `shared-utils` 不包含业务状态。

## 根脚本

在 `frontend/` 目录执行：

| 命令 | 说明 |
|---|---|
| `npm install` | 安装整个 workspace 的依赖 |
| `npm ci` | 按 `package-lock.json` 可复现安装 |
| `npm run dev:admin` | 启动 admin Vite 开发服务器，默认 `http://127.0.0.1:5173` |
| `npm run build:admin` | 先做 TypeScript 检查，再构建 admin 到 `apps/admin/dist/` |
| `npm run preview:admin` | 预览生产构建，默认 `http://127.0.0.1:4173` |
| `npm run dev:portal` | 启动 portal Vite 开发服务器，默认 `http://127.0.0.1:5174` |
| `npm run build:portal` | 先做 TypeScript 检查，再构建 portal 到 `apps/portal/dist/` |
| `npm run preview:portal` | 预览 portal 生产构建，默认 `http://127.0.0.1:4174` |
| `npm run typecheck` | `tsc --noEmit` 检查 admin、portal 与 workspace 共享源码 |
| `npm run lint` | ESLint 检查 admin、portal、packages 与 flat config，警告即失败 |
| `npm run test:admin` | 运行 admin 的 Vitest 组件测试 |
| `npm run test:portal` | 运行 portal 的 Vitest 组件测试 |
| `npm test` | 同 `npm run test:admin` |

## 本地开发

### 1. 启动后端

后端位于仓库根目录的 `backend/`（Rust 包 `mf-admin`），需要可用的 PostgreSQL。参考仓库根目录 `.env.example` 配置 `DB_PRIMARY_URL`，并设置至少 32 字符的 `JWT_SECRET`。首次以 `serve` 启动会自动初始化超级管理员（默认 `admin` / `model_ferry@123`，详见根目录 `README.md`）；如需覆盖，可设置：

```text
HTTP_ADDR=127.0.0.1:8080
ADMIN_INITIAL_USERNAME=admin
ADMIN_INITIAL_EMAIL=Admin@Example.com
ADMIN_INITIAL_PASSWORD=<至少 8 位的本地测试密码>
```

在仓库根目录执行：

```powershell
cargo run -p mf-admin
```

后端健康检查为 `GET /livez` 与 `GET /readyz`，admin API 前缀为 `/api/admin/v1`。

### 2. 启动 admin 前端

```powershell
cd frontend
npm ci
Copy-Item apps/admin/.env.example apps/admin/.env
npm run dev:admin
```

浏览器访问 `http://127.0.0.1:5173`。Vite 将 `/api` 代理到 `VITE_PROXY_TARGET`，默认 `http://127.0.0.1:8080`。未登录访问 `/` 或其他受保护路由会跳转 `/login`；登录后由 `GET /api/admin/v1/auth/me` 校验会话。

如果后端不在默认地址，修改 `apps/admin/.env` 的 `VITE_PROXY_TARGET`，例如 `http://127.0.0.1:18085`。修改环境变量后需要重启 Vite。

### 3. 启动 portal 前端

```powershell
cd frontend
Copy-Item apps/portal/.env.example apps/portal/.env
npm run dev:portal
```

浏览器访问 `http://127.0.0.1:5174`。portal 同样将 `/api` 代理到 `VITE_PROXY_TARGET`（默认 `http://127.0.0.1:8080`），接口前缀为 `/api/portal/v1`，token 存于 `localStorage` 的 `mf_portal_token`。成员邀请链接由后端 `PORTAL_PUBLIC_URL` 拼接（未配置时为相对路径 `/register?token=...`）。

## 环境变量

环境文件位于 `apps/admin/.env` 与 `apps/portal/.env`，模板分别为各自目录下的 `.env.example`。不要提交真实环境文件或凭据；两个应用的变量语义一致。

| 变量 | 默认值 | 说明 |
|---|---|---|
| `VITE_API_BASE_URL` | 空 | 生产环境 API 源或前缀。留空表示与前端同源，请求路径以 `/api/admin/v1` 开头；若前后端分域可填 `https://api.example.com` 或统一前缀 |
| `VITE_GATEWAY_PUBLIC_BASE_URL` | `https://api.example.com` | 门户模型广场 Rest API curl 示例使用的公网网关地址；本地开发建议 `http://127.0.0.1:8090`，生产构建配置真实公网地址；末尾 `/` 会自动去除 |
| `VITE_PROXY_TARGET` | `http://127.0.0.1:8080` | 仅开发服务器使用，`/api` 请求转发到此后端地址 |

`VITE_API_BASE_URL` 在构建时注入；`VITE_PROXY_TARGET` 由 Vite 开发代理读取。`VITE_GATEWAY_PUBLIC_BASE_URL` 同样在构建时注入：本地 `apps/portal/.env` 配 `http://127.0.0.1:8090`，生产构建配置真实公网网关地址；未配置时 curl 示例回退 `https://api.example.com`。认证 token 存于 `localStorage` 的 `mf_admin_token`，符合当前 MVP 约定，不使用 Cookie。

## 认证与路由

| 路由 | 访问控制 | 页面 |
|---|---|---|
| `/login` | 仅未登录；已有有效会话自动回 `/` | 管理员登录 |
| `/` | 需要登录 | 仪表盘：真实欢迎/角色、会话与账号状态、近 7 天用量 KPI（请求数/总 Token/成本/毛利/成功率/平均首包，空数据为 0 并显示「暂无用量数据」；显式传最近 7 个 UTC 自然日的 `from/today-6d 00:00:00.000Z ~ to/today 23:59:59.999999Z`，标题保持「用量概览（近 7 天）」）、快捷入口（修改密码；超管另有管理员账号管理）与最近活动空态 |
| `/tenants` | 需要登录（任意 active 管理员） | 租户管理（租户与用户合并的树状列表，调用 `GET /api/admin/v1/tenants/tree`；租户父行展示名称/Slug/状态/联系人/余额/创建时间及「API Key」「编辑」「停用/启用」「删除」操作，自动展开当前页显示用户子行；用户子行展示显示名称、角色 Tag、状态 Tag 与禁用原因（手动禁用/租户禁用连带）、邮箱、注册时间、最近登录及启停 Switch（PATCH `/users/{id}` 仅提交 `status`），无新建/编辑/删除用户入口；关键字搜索同时匹配租户名称/Slug 与用户邮箱/姓名，支持租户状态筛选与按租户分页；API Key 抽屉只读展示租户全部 Key（名称/前缀/状态/创建者/分配对象/最近使用/创建时间）并仅提供启用/停用开关（状态筛选、分页），无创建/删除/分配/改名入口；停用前确认会连带禁用启用中成员，启用弹窗列出被禁用成员并按默认勾选规则选择恢复；无新建入口，删除冲突展示后端原因） |
| `/users` | 需要登录（任意 active 管理员） | 兼容重定向到 `/tenants`（用户管理已并入租户管理树状列表，侧栏不再单独展示「用户管理」） |
| `/wallets` | 需要登录（任意 active 管理员） | 钱包列表（余额/冻结/信用额度/版本，余额展示为元）与账本只读抽屉；操作列「调账」打开调账弹窗（金额元可正可负、原因必填、可选 8~128 字符幂等键），成功后刷新钱包与账本 |
| `/recharges` | 需要登录（任意 active 管理员） | 充值审核：状态/租户/关键字筛选与分页列表（金额格式化为 `1,234.56` 元、状态 Tag），详情抽屉展示订单与凭证并可下载凭证；待审核订单可通过（确认弹窗，提交 JSON 对象）或驳回（备注 1~500 字必填） |
| `/admin-users` | 需要登录且 `role=super_admin`；普通 `admin` 显示 403「仅超级管理员可访问」且不请求账号列表 | 管理员账号管理（列表、搜索、分页、新增、编辑、启停、重置密码） |
| `/channels` | 需要登录（任意 active 管理员） | 渠道管理（仅渠道维护，无供应商 Tab）：支持状态/关键字筛选、分页列表（名称、Base URL、协议 Base URL 摘要、权重、状态、密钥数；无供应商列）、新建/编辑（无供应商选择；弹窗字段顺序为渠道名称 → Base URL（提示：OpenAI/Anthropic 填到版本前缀如 `https://api.openai.com/v1`，Gemini AI Studio 填 `https://generativelanguage.googleapis.com`（或 `/v1beta`），Vertex AI 填 `https://{location}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}`（或 `/publishers/google/models`）；校验仅要求 http(s)://）→ 各协议 Base URL（可选覆盖）动态行（协议下拉 + URL，默认留空使用 `base_url`，示例 DeepSeek Anthropic（`anthropic_messages`）= `https://api.deepseek.com/anthropic`、Vertex AI Gemini（`gemini_generate_content`）= `https://us-central1-aiplatform.googleapis.com/v1/projects/{project}/locations/us-central1`；提交/回显 `protocol_base_urls`，同协议不可重复）→ 首个密钥（仅创建时可选，编辑无此字段）→ 权重 0~1000 与状态同一行两列 → 备注（最后）；创建/编辑弹窗不含「认证配置」区块且不提交 `auth_config`（新建缺省由后端默认 bearer + `Authorization` + `Bearer `；编辑不带 `auth_config` 保持原值），认证配置仅在渠道列表行「认证配置」弹窗维护（默认 Bearer + `Authorization` + `Bearer ` + 空额外 Header，可切换 none/api_key_header））与删除确认（有密钥返回 409 并提示），行内密钥入口在密钥数为 0 时显示「配置密钥」否则「密钥池」，并提供「连通性测试」占位提示；行内「认证配置」弹窗可编辑渠道认证（未配置时默认 Bearer + `Authorization` + `Bearer `，保存 PATCH `auth_config` 并刷新，重新打开回显已保存值；字段仅认证类型 none/bearer/api_key_header、Header 名、值前缀与额外 Header，无 Query）。密钥池抽屉展示标签、`••••`+末 4 位、权重、启停开关与过期时间，支持新建密钥（密钥为密码输入框，仅创建/轮换时提交，保存后不回显）与编辑（密钥留空不轮换），列表与详情永不显示明文或密文 |
| `/models` | 需要登录（任意 active 管理员） | 模型管理：Tabs 顺序「模型别名」「模型折扣」（租户折扣已迁出为独立 `/tenant-discounts` 页面；路由目标、价格与用量映射 Tab 已移除；用量映射统一在计费项页「映射」抽屉维护）。模型别名 Tab 支持关键字/状态筛选、分页、新建/编辑/删除；列表包含名称/归属方/状态/上架状态/能力摘要/当前版本/路由目标数/更新时间/操作，上架状态由 `is_listed` 展示「已上架/未上架」Tag（Tooltip「配置路由目标后自动上架，租户可见」），能力摘要展示输入→输出模态 Tag、对外协议 Tag（OpenAI Chat / OpenAI Responses / Anthropic Messages / Gemini generateContent，REQ-041）、工具/结构化标记、思考模式与多选推理强度 Tag（`思考:开·low/high/max`/`思考:关`，所选集合按 low/medium/high/xhigh/max 顺序以 `/` 连接）、上下文/最大输出，当前版本列展示 `active_version（version_count 个版本）`（无生效版本时显示 `未设置（version_count 个版本）`）；操作列提供「版本管理」（打开右侧 `VersionManagerDrawer`，标题 `版本管理 · <模型名>`，`width=960`，版本表展示版本、状态 Tag（生效/停用）、描述、路由数、价格摘要（`无价格` 或 `<币种> · <N> 项`）、创建时间、激活时间、操作（「切换生效」Popconfirm「切换后新请求将使用该版本路由与价格，历史版本与售价保留」、「编辑描述」与危险色「删除」Popconfirm：非生效版本「删除版本 X？该版本下路由与价格将一并删除」、生效版本且有剩余版本「删除生效版本 X？将自动切换到剩余最新版本」、最后一个版本「删除最后一个版本 X？删除后模型将变为无版本（未上架，门户不可见）」，确认后调用 DELETE 版本接口并刷新版本/模型别名/路由目标/价格缓存；版本表无数据时显示 Empty 空态「暂无版本」）；「新建版本」弹窗含版本号（1~32 位字母/数字/`. _ -`）、描述及默认勾选的「复制当前生效版本路由与价格」（零版本时禁用复制复选框），提交 `copy_from_version_id`（勾选=生效版本 id，取消=`null`），成功后刷新版本/模型别名/路由目标/价格缓存；零版本新建的首个版本自动生效）、「价格配置」（打开右侧 `PriceConfigDrawer`，标题 `价格配置 · <模型名>`，`width=920`，顶部「版本」Select 默认生效版本并标注（生效/停用），非生效版本提示「非生效版本，不影响线上」；按所选 `version_id` 加载该版本价格，历史版本价格可查看/编辑；无价格空态+新建、有价格回显编辑，create 携带 `version_id`（默认生效版本）、update 按价格 id 更新且不携带 `version_id`（版本随价格），保存后刷新价格/模型别名/版本摘要；抽屉内「价格试算」打开 `BillingPreviewDrawer` 并可选择试算版本，币种仅人民币 CNY/美元 USD 下拉默认 CNY；模型无版本时显示提示「该模型暂无版本，请先在版本管理中创建版本」、隐藏价格表单且不请求价格列表）、「路由目标」（跳转 `/route-targets?alias_id=<id>`）、「编辑」「删除」。模型别名弹窗 `width=760`：创建模式名称下方强提示「模型别名创建后不可修改，请仔细填写（自动转为小写）」并前端 `toLowerCase()` 提交；编辑模式名称禁用且 tooltip/extra「创建后不可修改」，PATCH 不提交 `name`；「模型能力」区 6 字段为 3 行两列（输入模态|输出模态、支持结构化输出|支持工具、最大上下文 tokens|最大输出 tokens）；后续「思考模式」区含开关 `thinking_enabled`（默认开 `true`）与推理强度 `reasoning_efforts` 多选（`Select mode="multiple"`，选项 low/medium/high/xhigh/max，创建默认全选 5 档、编辑回显所选、至少选 1 项，提交按 low/medium/high/xhigh/max 规范化排序；关闭时禁用并提示「关闭后不启用推理」；附映射说明 minimal→low、low→low、medium→high、high→high、xhigh→high、max→max、ultra→max，未传 effort 默认 high（若未支持则取所选最高档），目标档未选中时取 ≤ 目标档的最高所选档，否则取所选最低档）；描述字段位于思考模式区之后/能力说明之前；输入/输出模态多选（文本/图片/音频/视频，默认文本且至少 1）、支持结构化输出/支持工具 Switch、最大上下文/最大输出 tokens 正整数（新建默认 1000000/128000；编辑回显已有值，后端返回 null 时表单默认显示 1000000/128000；最大输出 ≤ 最大上下文），创建/编辑回显并提交 8 个能力字段（含 `thinking_enabled`/`reasoning_efforts`）。 |
| `/tenant-discounts` | `tenant_discount:read`（super_admin/admin/finance）；operations 无权限并返回 403 | 定价与限流 / 租户折扣独立页：按租户、模型、渠道与上游 Key 配置折扣（同批次多模型聚合一行，支持新增/批量编辑/整批删除）；命中租户折扣后优先于模型默认折扣 |
| `/fx-settings` | `fx:read`（super_admin/admin/finance）；保存需 `fx:manage`（super_admin/finance），普通 admin 只读禁用表单且无保存按钮；operations 无权限 | 定价与限流 / 汇率设置独立页：配置汇率加价默认 bp 与分币种覆盖、汇率源 URL、刷新周期、过期阈值与手动汇率；保存调用 `PATCH /api/admin/v1/fx/settings` |
| `/billing-schedules` | `schedule:read`（super_admin/admin/finance）；维护需 `schedule:manage`（super_admin/finance），普通 admin 只读无新建/编辑/删除按钮；operations 无权限 | 定价与限流 / 时段规则独立页：维护全局命名时段规则库（名称/时区/规则摘要/使用模型数/更新时间/操作，新建/编辑弹窗含星期/时间窗/节假日/倍率规则编辑，删除被引用返回 409 提示） |
| `/tenant-rate-limits` | `tenant_rate_limit:read`（super_admin/admin/finance/operations）；维护需 `tenant_rate_limit:manage`（super_admin/admin/operations），财务只读 | 定价与限流 / 租户限流独立页：配置租户级（模型为空，聚合全部模型）或租户+模型级 RPM/TPM 规则（RPM 与 TPM 至少一项，空维度不限）；租户必填、模型可选；模型规则仅约束该租户+模型，同租户其他模型走平台默认配置；租户编辑弹窗不再展示 RPM/TPM 配置 |
| `/route-targets` | 需要登录（任意 active 管理员） | 路由目标独立页：标题「路由目标」，subtitle「配置模型在各渠道的上游路由；按优先级升序尝试，失败自动 fallback 到下一路由；同一模型可配置多条路由；生效版本存在路由目标即视为已上架，租户可见」；模型别名 Select 筛选（可清空=全部，初始读取 URL `alias_id` 预选并同步）、版本 Select 筛选（选中模型后加载该模型版本，显示生效/停用，可清空=全部版本）、关键字搜索（placeholder「搜索模型别名/渠道」，后端仍匹配模型别名/渠道/上游模型）与「新建路由目标」；选中无版本模型时显示提示「该模型暂无版本，请先在版本管理中创建版本」并禁用「新建路由目标」；列表按 `alias_id + version_id`（模型+版本）聚合，同一模型版本的多条路由目标合并为一行（REQ-060）：模型别名、版本（version + 生效/停用 Tag）、渠道（组内全部 `channel_name` 去重保序 Tag，不显示 base_url，Tag title 含对应 `upstream_model`/优先级/权重）、协议（组内 `protocols` 并集按协议白名单顺序 Tag，title 含来源渠道）、优先级/权重（组内去重升序 ` / ` 连接，全部相同显示单值）、更新时间（组内最大 `updated_at`）、操作（编辑打开抽屉固定该模型版本并加载该版本全部路由目标；删除 Popconfirm 文案「将删除该模型版本下 N 条路由目标，是否继续？」确认后逐条 `DELETE` 组内路由目标，失败提示并刷新）；无上游模型列、无变换方式/能力覆盖列；列表请求 `GET /api/admin/v1/route-targets` 固定 `page=1&page_size=100` 后前端聚合，搜索/模型/版本筛选保持服务端过滤，聚合行分页（当前页/每页条数与总数）在前端完成，若后端 `total > 100` 显示仅前 100 条参与聚合的提示；新建/编辑均使用右侧 `RouteTargetFormDrawer`（宽 800，标题「新建路由目标」/「编辑路由目标」，底部「取消」/「创建」/「保存修改」）：顶部模型别名下拉（新建可选/预选，编辑只读）与版本选择（新建加载所选模型版本，默认生效版本、可切换；无版本时提示并禁用提交；编辑只读显示版本）；渠道行列表（至少 1 行，可「添加渠道」/「删除」，仅多行时允许删除，新增行优先级自动上一行 +1，空列表添加首行默认 100）每行包含渠道（仅 active 渠道，显示 `名称（host）`；编辑回显历史渠道）、上游模型名（默认模型别名）、上游协议多选（默认 `openai_chat`，保持选择顺序，至少 1 项，可清空）、优先级 0~1000、权重 0~1000；每行实时展示「协议变换预览」：按模型 `entry_protocols`（缺省三协议）逐项显示入口协议在行协议中为 `透传`（绿色 Tag），否则为 `归一化`（橙色 Tag，Tooltip 说明 + 目标上游协议下拉 `→ [协议 ▼]`，选项为该行已选 `protocols` 的协议名称，默认首个协议，可改选其他已选协议并实时更新预览与提交值）；未选协议时提示「请选择上游协议」；行协议变化时清理 `normalize_targets` 中目标协议不在新 `protocols` 的失效映射；校验至少 1 行、每行渠道/上游模型/至少 1 个协议必填、同一版本内不得重复 `channel_id + lower(upstream_model)`（前端提示「同一版本内不能重复配置相同的渠道与上游模型」）；创建按行顺序逐条 `POST /models/{alias_id}/targets`（携带 `version_id`/`channel_id`/`upstream_model`/`priority`/`weight`/`protocols`/`normalize_targets`，其中 `normalize_targets` 仅包含非透传入口协议 → 用户选择或默认首个上游协议，全支持时为 `{}`）；编辑加载该模型版本全部路由目标（`GET /models/{alias_id}/targets?version_id=`）作为渠道行并回显 `normalize_targets`，加载中或失败时禁用「保存修改」「添加渠道」且不发送写请求，失败 Alert 提供「重试」按钮重新触发查询，成功加载后恢复编辑；提交按差异执行：先 `DELETE` 被删行，再仅对 `channel_id`/`upstream_model`/`protocols`/`priority`/`weight`/`normalize_targets` 有变化的已有行 `PATCH`，最后 `POST` 新增行（避免删除后复用同渠道+上游模型被 409 拒绝），成功后提示「路由目标已创建/已更新」并刷新 `route-targets-global`/`route-targets`/`model-aliases`/`model-versions` 缓存；失败提示错误并刷新列表（已创建条目可见）。变换方式由网关按入口协议是否在 `protocols` 中自动推导（在则透传，否则按 `normalize_targets` 选择目标上游协议，缺省回退首个可用协议），能力由模型级能力字段决定。 |
| `/usage-logs` | 需要登录（任意 active 管理员） | 用量日志：仅展示请求日志（无 Tabs，账单报表已迁出为独立 `/billing-reports` 页面）；支持关键字/模型/状态/租户/日期范围筛选与分页列表（请求 ID、Key、租户、模型、状态、Token、成本、耗时、创建时间），行点击或「详情」打开抽屉展示请求全字段、价格快照/原始用量与上游尝试（attempt_index/渠道/上游模型/状态/错误分类/HTTP/Token/成本/首包/耗时，空态「暂无上游尝试」） |
| `/billing-reports` | 需要登录（任意 active 管理员） | 账单报表独立页（侧栏「财务与账单」分组，与充值审核同组）：标题「账单报表」，按 Key/租户/模型/渠道切换维度、租户/模型/日期范围筛选与分页，空态「暂无账单数据」 |
| `/billing-items` | 需要登录（任意 active 管理员） | 计费项独立页（侧栏「用量计费」分组，与用量日志同组）：标题「计费项」，复用 `BillingItemsTab`，支持关键字/状态筛选、分页（含内置视频输出 `video_output_tokens`）、新建（code 小写 snake_case 唯一、name、unit、category、description）、编辑（code 不可改）、启停与删除（被映射或价格引用返回 409）；操作列「映射」（位于编辑前）打开右侧 `BillingItemMappingDrawer`（标题 `用量映射 · <名称>(<code>)`）：组合 `GET /api/admin/v1/usage-mappings?item_code=&page_size=100` 与协议模板 API 仅展示 7 个标准协议行（`openai_chat`/`openai_responses`/`anthropic_messages`/`gemini_generate_content`/`bedrock_converse`/`openai_images`/`openai_audio`，协议名称/状态/映射配置摘要/操作；不再显示厂商协议行），状态 Tag 区分「不适用/未映射」：仅预置计费项（7 标准协议模板 items 的 item_code 并集 + 官方无字段预置项 `image_input_count`/`video_input_seconds`/`video_output_seconds`）在无映射行且当前协议模板 items 不含该项时显示「不适用」（Tooltip「官方标准协议 usage 无对应字段，可按需新增自定义映射」），预置项模板含该项但无映射行或自定义计费项无映射行显示「未映射」，两者映射配置列均为「—」且仍保留「新增映射」（协议下拉仅列上述 7 个标准协议，POST）；已映射支持编辑（协议只读，可改 config/status，PATCH）与删除（Popconfirm，DELETE）；config 支持简写路径（如 `usage.prompt_tokens`）或 JSON 对象，校验 JSON 合法性与基本结构，保存后刷新映射与模板缓存；抽屉只读展示该计费项的模型别名覆盖列表；用量映射编辑仅 super_admin 可写，普通 admin 只读（隐藏新增/编辑/删除并提示）。 |
| `/audit-logs` | 需要登录（任意 active 管理员，只读） | 审计日志：动作/对象类型/操作者类型/日期范围筛选与分页列表（时间、操作者 `actor_name` 或 `actor_type`、动作、对象 `target_type:target_id`、IP），行点击打开详情抽屉展示 detail JSON、请求 ID、IP 与创建时间，空态「暂无审计记录」 |
| `/settings` | 需要登录；基础设置保存仅 `role=super_admin`，普通 `admin` 隐藏保存按钮并禁用表单；供应商维护任意 active 管理员可操作 | 系统设置：Tabs 顺序「基础设置」「供应商」「配置版本」（计费项已迁出为独立 `/billing-items` 页面，汇率与时段规则已迁出至「定价与限流」下的 `/fx-settings`、`/billing-schedules` 页面；配置版本 Tab 保留版本历史筛选与网关节点空态说明） |
| `*` | 需要登录 | 404 页面 |

侧边栏按「工作台（仪表盘）」「租户（租户管理）」「财务与账单（充值审核、钱包、账单报表）」「渠道与模型（渠道管理、模型管理、路由目标）」「定价与限流（租户折扣、汇率设置、时段规则、租户限流）」「用量计费（用量日志、计费项）」「系统（管理员账号、审计日志、系统设置）」分组，当前路由为浅蓝 pill 高亮；折叠后显示图标与 `title`，展开态显示 Model Ferry / 模渡横版 Logo。顶栏展示平台名（读取 `/settings` 的 `platform_name`，失败回退「模渡」），并提供面包屑、仅过滤当前角色可见页面的导航搜索（无结果空态）、通知空态「暂无通知」与用户菜单；普通管理员搜索不到「管理员账号」。计费项维护从「系统设置」迁出为「用量计费」分组下的独立 `/billing-items` 页面，供应商维护保留在「系统设置」。

「管理员账号」仅对 `role=super_admin` 显示；普通管理员看不到入口，深链访问由 `RequireSuperAdmin` 渲染 Ant Design 403 `Result`。管理员账号列表由后端排除内置 `admin`，前端不展示、不补全该账号，也不展示 `password_hash`。

角色与权限（RBAC，REQ-061）：后端新增 `operations`（运营）与 `finance`（财务），登录与 `/auth/me` 返回 `permissions[]`，前端按权限渲染菜单/路由/按钮（`getPermissionsForUser` 对无权限列表的旧会话按角色回退）：
- `super_admin` 全部权限；`admin` 保留历史权限；
- `operations`：仪表盘（隐藏成本/毛利/利润图表与最近活动）、租户管理（隐藏余额与删除）、渠道管理（不能修改成本折扣）、模型管理（仅模型别名/版本/编辑/删除，无模型折扣/价格配置）、模型路由、用量日志（隐藏成本列/费用/扣费明细/价格快照）、定价与限流 / 租户限流（可管理）；无钱包/充值/账单报表/租户折扣/汇率设置/时段规则/计费项/审计/系统设置菜单，深链返回 403「当前角色无权访问该页面」；
- `finance`：仪表盘财务视图、租户管理只读（无操作列）、钱包/充值审核/账单报表、定价与限流（租户折扣、汇率设置、时段规则可编辑，租户限流只读）、模型管理（只读目录 + 模型折扣 + 价格配置）、渠道管理只读且仅可「设置成本折扣」、用量日志/计费项、审计日志只读；隐藏模型路由/系统设置/管理员账号并拒绝深链。
- 后端对所有路由按权限点强制校验；运营请求的用量概览/列表/详情财务字段服务端脱敏，渠道接口对财务隐藏 `auth_config`，租户余额对无 `wallet:read` 角色脱敏。

接口契约：

- `GET /api/admin/v1/auth/credential-challenge?purpose=login|change_password|admin_create|admin_reset`：返回一次性 `{challenge_id,key_id,algorithm,public_key_jwk,expires_at}`；前端 `api/credentialCrypto.ts` 使用浏览器 WebCrypto 生成 AES-256-GCM key，加密操作 JSON（AAD=`challenge_id`），再用 RSA-OAEP-SHA256 公钥加密 AES key，统一提交 `credential:{challenge_id,key_id,encrypted_key,iv,ciphertext}`。
- `POST /api/admin/v1/auth/login`：`{identifier, credential}` → `{access_token, token_type, expires_in, user}`；失败时读取统一错误包 `{error:{code,message,request_id}}`。请求体不再包含明文 `password`。
- `GET /api/admin/v1/auth/me`：携带 `Authorization: Bearer <token>` 恢复当前用户；失败时清除本地会话并返回登录页。
- `POST /api/admin/v1/auth/logout`：携带 Bearer token，成功返回 204。无论接口成功、失败或超时，前端都会清除 token、用户信息与 React Query 缓存并跳转 `/login`。
- `POST /api/admin/v1/auth/change-password`：`{credential}` → 204（purpose=`change_password`，加密明文 `{current_password,new_password}`）；顶栏账号菜单「修改密码」对所有已登录管理员开放，成功后保持当前会话并提示，其他会话由后端撤销。
- `GET/POST /api/admin/v1/admin-users`：服务端分页/关键字列表与新增管理员（默认 `page=1&page_size=20`，页大小 10/20/50/100，新密码至少 8 位且不超过 1024 字节）；创建请求为 `{username,email,display_name,role,credential}`（purpose=`admin_create`，加密明文 `{password}`）。`PATCH /api/admin/v1/admin-users/{id}` 编辑资料/角色/启停（停用时后端撤销目标全部会话，重新启用不会恢复旧令牌）；`POST /api/admin/v1/admin-users/{id}/reset-password` 接收 `{credential}`（purpose=`admin_reset`，加密明文 `{new_password}`）。当前登录用户自己的角色/状态控件禁用，且不提供停用与重置密码动作。
- `GET /api/admin/v1/recharge-orders?status&tenant_id&keyword&page&page_size`、`GET /api/admin/v1/recharge-orders/{id}`：充值订单分页/筛选列表与详情（含凭证元数据）；`GET /api/admin/v1/recharge-orders/{id}/attachments/{attachment_id}` 返回凭证原始字节（Bearer token 下载）。
- `POST /api/admin/v1/recharge-orders/{id}/approve`：请求体必须为 JSON 对象（无备注时为 `{}`，有备注时为 `{review_remark}`），通过后订单入账并返回 `{order, wallet}`；重复或非待审核返回 409。`POST /api/admin/v1/recharge-orders/{id}/reject`：请求体 `{review_remark}`（1~500 字必填），不产生账本变动。
- `GET /api/admin/v1/tenants/{id}/keys?status&page&page_size`：租户 Key 只读列表（同 KeySummary 字段，不含明文/哈希；租户不存在 404）。`PATCH /api/admin/v1/tenants/{id}/keys/{key_id}` 请求体 `{status}`（active/disabled）用于启停；不提供 admin 创建/删除/分配/改名。
- `POST /api/admin/v1/tenants/{id}/wallet/adjust`：`{amount, reason, idempotency_key?}`，`amount` 为有符号整数分（`0` 非法，负数不得使余额为负，越界返回 409），`reason` 1~500 字必填，`idempotency_key` 可选 8~128 字符且不含空白；成功返回 `{wallet, ledger}`。
- `GET/POST /api/admin/v1/providers` 与 `GET/PATCH/DELETE /api/admin/v1/providers/{id}`：供应商仅为目录信息（响应 `code`/`name`/`status`/`remark`，无 `auth_config`、无 `channel_count`）；分页/状态/关键字列表、新建（`code` 唯一且不可修改）、编辑与删除（被模型别名 `provider_id` 引用返回 409）；创建/更新请求仅 `code`/`name`/`status`/`remark`。
- `GET/POST /api/admin/v1/channels` 与 `GET/PATCH/DELETE /api/admin/v1/channels/{id}`：渠道独立于供应商，分页列表（支持 `status`/`keyword`，含 `key_count`/`auth_config`/`protocol_base_urls`，无 `provider_*` 字段）、新建/编辑（无 `provider_id`；`base_url` 必须 `http(s)://` 且 ≤255、`protocol_base_urls` 为协议 code → 对应 Base URL 覆盖对象（键须为协议白名单、值 http(s) URL ≤255，默认 `{}`=使用 `base_url`）、`weight` 0~1000，名称允许重名）、删除（有密钥返回 409）与连通性测试占位 `POST /api/admin/v1/channels/{id}/test` → `{channel_id,status:"not_implemented",message}`（不发起外部请求）；新建未传 `auth_config` 时使用默认值（bearer + `Authorization` + `Bearer ` + 空 `extra_headers`），PATCH 整体替换渠道配置（用于创建/编辑与列表「认证配置」弹窗）；`auth_type` 另支持 `service_account`（Google Service Account 私钥自动换 token，认证配置弹窗可填 Service Account 邮箱 / Token URI / Scope，私钥以完整 Service Account JSON 或 PEM 粘贴到渠道密钥池）；新建可传可选 `initial_secret`（8~16384）同事务创建首个密钥并返回 `key_count=1`。
- `GET/POST /api/admin/v1/channels/{id}/keys` 与 `PATCH/DELETE /api/admin/v1/channels/{id}/keys/{key_id}`：渠道密钥池分页列表（支持 `status`，仅返回 `secret_last4`，响应永不含明文或密文）、新建（`label` 同渠道唯一、`secret` 8~16384 仅提交一次，支持 Service Account JSON/PEM）、编辑（`secret` 提供则轮换、`expires_at` 显式 `null` 清空）与删除。
- `GET/POST /api/admin/v1/models` 与 `GET/PATCH/DELETE /api/admin/v1/models/{id}`：模型别名分页列表（支持 `keyword`/`status`，含 `target_count`/`is_listed`/`provider_id`/`provider_name`/`owned_by`/`active_version_id`/`active_version`/`version_count` 与 8 个能力字段 `input_modalities`/`output_modalities`/`supports_structured_output`/`supports_tools`/`max_context_tokens`/`max_output_tokens`/`thinking_enabled`/`reasoning_efforts`；能力默认 `["text"]`/`["text"]`/false/false、tokens 新建缺省 1000000/128000、`thinking_enabled=true`、`reasoning_efforts` 默认全选 `["low","medium","high","xhigh","max"]`，`reasoning_efforts` 非空、不重复且仅允许 low/medium/high/xhigh/max（非法 400），模态非空去重且白名单 text/image/audio/video、tokens 为正整数且最大输出 ≤ 最大上下文；PATCH 支持两字段部分更新）、新建/编辑（创建时 `name` 去空白并转小写，1~64 且匹配 `^[a-z0-9][a-z0-9._/-]{0,63}$`，小写唯一 409，自动创建 `v1` 生效版本；创建后名称不可修改，PATCH 传入不同 `name` 返回 400 `model_alias_name_immutable`；新建必填 `provider_id`、更新可选；`description` ≤500、`status` active/disabled；`owned_by` 自动取供应商名称且不接受输入）与删除（存在路由目标或价格返回 409）。
- `GET/POST /api/admin/v1/models/{alias_id}/versions`、`POST /api/admin/v1/models/{alias_id}/versions/{version_id}/activate`、`PATCH/DELETE /api/admin/v1/models/{alias_id}/versions/{version_id}`：版本列表 `{items:[{id,alias_id,version,description,status,activated_at,route_count,price_summary:{has_price,currency,item_count},created_at,updated_at}]}`（`status` active/inactive）；创建 body `{version,description?,copy_from_version_id?}`（版本名 `^[A-Za-z0-9._-]{1,32}$` 唯一 409；省略 `copy_from_version_id` 复制当前生效版本路由与价格，显式 `null` 不复制，或指定版本 id 复制；新版本 inactive，零版本模型创建的首个版本自动 active）；激活事务内旧 active→inactive、目标→active（单活，幂等）；PATCH 可改 `version`/`description`；DELETE 级联删除该版本路由目标与价格（不存在/跨模型 404），删除生效版本且仍有剩余版本时自动将剩余最新版本设为 active，删除最后一个版本后模型变为零版本（`active_version_id=null`、`active_version=null`、`version_count=0`、`is_listed=false`、`target_count=0`，门户不可见）；零版本模型价格/路由创建返回明确 4xx。
- `GET/POST /api/admin/v1/models/{id}/targets` 与 `PATCH/DELETE /api/admin/v1/models/{id}/targets/{target_id}`：路由目标列表（GET 支持 `version_id?` 默认生效版本；响应含 `version_id`/`version`/`channel_name`/`provider_code`/`channel_status`/`protocols`/`normalize_targets`，其中 `provider_code` 取自模型别名绑定供应商，未绑定为空串）、新建/编辑（POST 支持 `version_id?` 默认生效版本；任一 active 渠道均可选，不限制供应商关系；仅接受 `channel_id`、`upstream_model` 1~128、`priority` 0~1000 默认 100 且**升序 = 高优先**、`weight` 0~1000 默认 1、`protocols` 有序非空协议白名单子集且默认 `["openai_chat"]`、`normalize_targets` 可选对象（key 为入口协议白名单，value 必须属于该路由 `protocols`，省略默认 `{}`，非法 400）、`version_id`；`deny_unknown_fields` 下旧字段 `transform`/`capabilities` 返回 `400`；同版本+渠道+小写上游模型 409，同一版本可为不同渠道/优先级创建多条路由目标以支持 fallback；PATCH/DELETE 按 target id，版本随 target）与删除。变换方式由网关自动推导（入口协议 ∈ `protocols` → passthrough，否则优先采用 `normalize_targets[入口协议]` 且目标协议在 `protocols` 内，否则取首个已实现上游协议翻译）；能力由模型级能力字段决定，路由目标不再保存覆盖。
- `GET /api/admin/v1/route-targets?alias_id&version_id&channel_id&keyword&page&page_size`：全局路由目标分页列表（`{items:[{id,alias_id,alias_name,version_id,version,is_active_version,channel_id,channel_name,channel_base_url,upstream_model,protocols,normalize_targets,priority,weight,created_at,updated_at}],total,page,page_size}`，响应不含 `transform`/`capabilities`，默认返回全部版本，可按 `version_id` 过滤，按 `priority ASC, weight DESC, id ASC` 排序；`keyword` 匹配模型别名/渠道名/上游模型；写操作仍走既有嵌套端点）。
- `GET/POST /api/admin/v1/models/prices` 与 `GET/PATCH/DELETE /api/admin/v1/models/prices/{id}`（兼容旧 `/api/admin/v1/prices`）：模型价格新结构，响应 `{id,alias_id,alias_name,version_id,version,is_active_version,currency,tier_scheme,schedule_id,schedule_name,schedule,items:[{id,item_code,per_units,prices,cost_prices,cost_mode,cost_mapping,status}],created_at,updated_at}`；创建按 `version_id` 唯一（重复 409；POST body 支持 `version_id?` 默认 alias 生效版本）、`items` 必填非空，PATCH 按价格 id 更新且不携带 `version_id`（版本随价格）、提供 `items` 时全量替换；`currency` 仅 CNY/USD（默认 CNY，其他返回 400 invalid_currency）；`GET /api/admin/v1/models/prices` 支持 `alias_id` + `version_id` 过滤（默认返回全部版本，含历史售价），`tier_scheme` 为 `{levels:[{key,when}]}`（末档无条件默认），create/update 请求使用 `schedule_id: string | null`（update null 清除，请求不含内嵌 `schedule`，传 `schedule` 返回 400；响应 `schedule` 为规则库解析出的只读 JSON `{timezone?,holiday_calendar?,rules:[{key?,when:{days?,time?,holiday?},multiplier_bp,applies_to?}]}`，无则 `{}`），`prices`/`cost_prices` 为按档位 key 或 `default` 的 micro 整数（0~1e15），`per_units` 1~1e9；价格表单档位编辑器顶部说明「档位按从上到下匹配，命中第一个条件即用该档价格；未命中任何条件用默认档（无条件，放最后）」，条件档位列表（每块 key 行 + 添加条件/上移/下移/删除档位，条件行位于 key 行下方且至少 1 条）与固定「默认档（无条件，最后匹配）」区块（仅默认档 key 输入与无条件说明，无添加条件/条件行/删除按钮）；提交时条件档位在前（`when` 非空）、默认档最后（`when: {}`），无档位且默认档 key 为 `default` 时提交 `levels: []`，价格键按各档位 key（含默认档 key）；前端售价/成本输入以定价币种「元」为单位（label `售价（<档位>）· 元` / `成本（<档位>）· 元`，最多 6 位小数，`InputNumber precision=6 step=0.000001 min=0 max=1000000000`，回显 `micro / 1,000,000` 去尾零，提交 `Math.round(元 × 1,000,000)` 为 micro 整数并校验换算后在 0~1e15 内，错误提示「金额需为 0 到 1000000000 元之间（最多 6 位小数）」）并展示辅助文案。`POST /api/admin/v1/billing/preview`（任意 active 管理员，只读试算）请求体 `{alias_id,version_id?,usage,request?,response?,protocol?,requested_at?,group_id?,fx_override?:{currency,market_rate,markup_bp}}`（usage 必填；`version_id` 默认 alias 生效版本；`protocol` 为可选上游协议，空则按别名首条路由协议或 `openai_chat`；不再接受 `provider_id`），响应 `{protocol,version,version_id,charge,level_key,schedule_rule_key,mapping_misses,warnings}`；`charge` 含 `pricing_currency`、`lines[]`（item_code/qty_micro/unit/level_key/unit_price_micro/per_units/amount_pricing_micro/time_rule_key/time_multiplier_bp/group_multiplier_bp/mapping_miss/fx_* /amount_market_cny_micro/amount_cny_micro/fx_cost_cny_micro/cost_fx_rate/cost_amount_cny_micro/context）、`total_pricing_micro`、`fx{market_rate,effective_rate,markup_bp,rate_id,source,fetched_at}`（费率为十进制字符串）、`charge_cny_micro`/`cost_cny_micro`/`margin_cny_micro`、`flags{estimated,incomplete,mapping_miss}`；错误统一 400 `{error:{code,message,request_id}}`（如 `price_book_not_found`/`fx_missing`/`alias_not_found`）。
- `GET/POST /api/admin/v1/groups` 与 `GET/PATCH/DELETE /api/admin/v1/groups/{id}`：分组分页列表（支持 `keyword`/`status`）、新建/编辑（`name` 1~64 小写唯一 409；`multiplier_bp` 万分比整数 1~100000，10000 = 1.0×；前端输入 0.0001~10.0 且最多 4 位小数并换算为 `multiplier_bp`，如 `0.8` → 8000）与删除。
- `GET /api/admin/v1/usage/requests?keyword&tenant_id&model&status&key_prefix&from&to&page&page_size`、`GET /api/admin/v1/usage/requests/{request_id}`：用量请求分页列表与详情（含 `attempts[]`，按 `attempt_index` 升序）；`GET /api/admin/v1/usage/overview?from&to` 返回 KPI totals、`days[]`（含 `upstream_cost_micro`/`profit_micro`）与 `channels[]`（含成功率、平均 TTFT、成本/上游成本/毛利）；`GET /api/admin/v1/usage/report?from&to&tenant_id&group_by&page&page_size` 返回按 Key/租户/模型/渠道聚合的报表。token/cost 字段均为整数（`cost_micro`/`upstream_cost_micro`/`profit_micro` 为微货币单位），前端仅展示时换算；日期范围以 RFC3339 UTC 传递，admin 仪表盘默认近 7 天并支持今日/近 7 天/近 30 天切换，report 默认近 30 天、requests 不限，分页 `page_size` 10/20/50/100。
- `GET /api/admin/v1/audit-logs?action&target_type&target_id&actor_type&actor_id&from&to&page&page_size`：审计分页列表（含 `actor_name` 联查，时间倒序，分页 1~100）。
- `GET/POST /api/admin/v1/billing-items` 与 `GET/PATCH/DELETE /api/admin/v1/billing-items/{id}`：计量项目录分页列表（`keyword`/`status`）、新建（`code` 小写 snake_case 唯一、`name`、`unit`、`category`、`description`）、编辑（`code` 不可改，可改 `status`）与删除（被映射或价格引用返回 409）。
- `GET/POST /api/admin/v1/usage-mappings`、`PATCH/DELETE /api/admin/v1/usage-mappings/{id}`、`GET /api/admin/v1/usage-mappings/templates`、`POST /api/admin/v1/usage-mappings/apply-template`：作用域为 `protocol_code`（协议模板）/`alias_id`（模型别名覆盖）二选一（无 `provider_id`），列表按 `protocol_code`/`alias_id` 过滤并返回 `protocol_code`；新增/更新支持 `config` 简写路径字符串或对象（`sources`/`constant`/`clamp_min` 等，前端做 JSON 语法校验）；模板接口返回 `{protocols:[{protocol_code,label?,items:[{item_code,config}]}]}`（前端兼容旧 `templates` 形状）；应用模板请求体 `{protocol_code}`（应用到协议模板）或 `{alias_id,protocol_code}`（生成模型别名覆盖），幂等。该系列接口（含协议模板与 `alias_id` 模型别名覆盖）为保留的**内部/兼容能力**，日常唯一映射维护入口为计费项页面「映射」抽屉（维护 7 标准协议模板，对同协议下全部模型公用），前端不再暴露模型别名覆盖编辑；其中协议模板仍严格只接受 7 标准协议。
- `GET /api/admin/v1/holidays?year&page&page_size`、`POST /api/admin/v1/holidays`、`DELETE /api/admin/v1/holidays/{date}`：节假日日历列表/新增/删除；`GET /api/admin/v1/fx/rates` 只读查询当前与历史汇率（空态空数组）。
- `GET/POST /api/admin/v1/billing-schedules` 与 `PATCH/DELETE /api/admin/v1/billing-schedules/{id}`：全局命名时段规则库 CRUD，响应 `{id,name,description,timezone,holiday_calendar,rules,used_by_count,created_at,updated_at}`（列表按 name 排序，兼容数组或 `{items}` 包裹）；写操作仅 `super_admin`（普通 admin 读 403），名称 1~64 且忽略大小写唯一（重名 409 `schedule_name_exists`）、时区 IANA ≤64、rules 复用时段规则校验（至少 1 条，非法 400）、删除被模型价格引用返回 409 `schedule_in_use`；模型价格 create/update 通过 `schedule_id`（`null` 清除）引用规则库。
- `GET /api/admin/v1/settings`、`PATCH /api/admin/v1/settings`：读取白名单设置项（`platform_name`、`portal_registration_enabled`、`portal_invite_enabled`、`fx_markup`、`fx_provider_url`（默认值 `https://open.er-api.com/v6/latest/USD`）、`fx_refresh_seconds`、`fx_stale_seconds`、`fx_manual_rates`、`platform_rate_limit_enabled`（默认 true）、`platform_default_rpm_limit`（默认 100）、`platform_default_tpm_limit`（默认 1000000），未落库返回默认值）；PATCH 请求体 `{values}` 仅提交需修改键，未知键/类型错/平台名 1~64 字符/非法 fx 或限流值返回 400，仅 `super_admin` 可写；基础设置页提供「平台限流配置」开关与默认 RPM/TPM 输入框（超管可编辑，普通管理员只读禁用）。
- `GET/PATCH/DELETE /api/admin/v1/tenants`（及详情）：租户 DTO 含 `group_id`/`group_name`（`group_id` 可空=默认 1.0×，校验分组存在且 active）；PATCH 支持 `group_id`（显式 `null` 清空分组），`contact_email`/`contact_phone` 显式 `null` 清空、省略保持原值，钱包与充值/调账金额统一 micro-CNY（1 元 = 1,000,000 micro，调账 `±1..=1e15`）。
- `GET /api/admin/v1/config/revisions?table_name&from&to&page&page_size`、`GET /api/admin/v1/config/revisions/latest`：配置版本分页列表（`table_name` 白名单校验）与最新 revision（无记录返回 `revision=0` 的空对象）。

任意已携带 token 的请求返回 401 时，共享 HTTP 客户端触发统一的会话清理。错误提示展示后端 `error.message`，并在副标题中给出错误码与 `request_id`。网络异常归一化为 `network_error`。

凭证加密依赖安全上下文（HTTPS 或 `localhost`）中的 `crypto.subtle`。浏览器不支持 WebCrypto 时前端直接提示错误且不发送请求，绝不回退明文；生产部署必须使用 HTTPS。挑战 TTL 120 秒、一次性消费，失败后重新提交会重新获取挑战。

### portal 路由与接口

| 路由 | 访问控制 | 页面 |
|---|---|---|
| `/register` | 仅未登录；已登录自动回 `/` | 无 token 时为租户开放注册表单（显示名、邮箱、邮箱验证码、密码+确认；不包含公司信息，注册后可到个人中心维护）；`?token=` 时先调用 `registration-info`，有效则显示成员注册表单（邮箱预填只读、邮箱验证码、显示名、密码+确认），无效/过期提示联系租户管理员重新生成；token 页面无公司信息入口 |
| `/register?token=...` | 仅未登录 | 成员邀请注册；成功后跳 `/login` |
| `/login` | 仅未登录 | 邮箱 + 密码（凭证信封，purpose=`portal_login`）；成功存 `mf_portal_token` 并进入 `/` |
| `/` | 需要登录 | 个人中心：公司信息未维护时只显示管理员信息（owner）/用户信息（member）（角色/显示名/邮箱），顶栏不显示占位租户名；维护后展示公司信息（公司名/标识/联系人邮箱/联系电话/状态）与管理员信息；所有已登录页面顶栏展示当前钱包余额（owner 与 member 均可见），个人中心增加「钱包余额」卡片（当前余额与更新时间）；owner 显示「编辑公司信息」与「成员管理」入口，member 只读 |
| `/models` | 需要登录（owner/member 均可见） | 模型广场：卡片展示 `GET /api/portal/v1/models` 返回的已上架模型（active 且有路由目标）：顶部一行供应商（可点击按钮，展示 `provider_name`；点击后带 `provider_id` 过滤列表并显示当前筛选 Tag 与「清除筛选」，再次点击同供应商或清除恢复全部，点击供应商不打开抽屉）、名称、描述、输入/输出模态 Tag、结构化输出/支持工具、思考模式/多选推理强度 Tag（开启/关闭与所选集合按 low/medium/high/xhigh/max 顺序以 `/` 连接，如 `low/high/max`）、最大上下文/最大输出 tokens（k/M 格式化）、支持协议 Tag（卡片左上角头像使用蓝色系配色），响应式 3/2/1 列、hover 可点击且无溢出；点击卡片其余区域打开右侧 720px 详情抽屉，展示名称/供应商/描述/输入输出模态/结构化输出/工具/思考模式与推理强度/最大上下文与输出/支持协议；「价格明细」展示币种、档位与计费项价格表，`pricing.schedule` 存在时在其下展示「分时规则」区块（名称/描述/时区，逐条格式化 `when.days`（mon-fri→周一至周五等）、`when.time`（字符串或数组）、`when.holiday`（`only`→既有时间段后追加「（仅节假日）」或单独显示「仅节假日」，`exclude`→「（非节假日）」或「非节假日」，`ignore`/空视为不限定；仅节假日/非节假日规则不误判为无条件）、无条件 `when`（不含 days/time/有效 holiday 限定）→「其他时段」、`multiplier_bp/10000` 倍率保留最多 2 位小数、`applies_to` 中文标注，若规则中无无条件规则则追加「其他时段：1 倍（基础价）」；无 schedule 不展示），卡片价格区显示「分时计价」小标签；「Rest API 调用示例」仅保留协议下拉与 API Key 下拉（懒加载 active Key，旧 Key `secret_available=false` 标注「需重建」并禁用，无格式下拉、无临时粘贴输入框），选择可用 Key 后调用 `GET /api/portal/v1/keys/{id}/secret` 预取完整 Key 并缓存在抽屉组件内存，复制 curl 时将示例中的 `$API_KEY` 全部替换为完整 Key（`openai_chat` → `POST https://api.example.com/v1/chat/completions`、`openai_responses` → `POST https://api.example.com/v1/responses`、`anthropic_messages` → `POST https://api.example.com/v1/messages` + `anthropic-version: 2023-06-01`，请求体 `model` 使用当前模型 name；其他协议展示协议名并提示「该协议请求示例待补充」；无 protocols 显示「暂无支持协议」）；未选 Key 复制保留 `$API_KEY` 并 warning「请先选择 API Key，已复制占位示例」，获取失败/旧 Key 提示需重新创建并复制占位示例；完整 Key 仅存内存，关闭抽屉/卸载即清空，不写 localStorage/sessionStorage/URL/日志；`navigator.clipboard` 不可用或失败时静默降级；含加载态、错误态与空态「暂无已上架模型」；成员与租户管理员均可见 |
| `/members` | 需要登录且 `role=owner`；member 显示无权限提示且不请求数据 | 租户成员列表（分页/搜索，展示禁用原因标签；普通成员行提供「移除」操作，经 Popconfirm 确认后调用 `DELETE /api/portal/v1/tenant/members/{id}`，owner 行不显示移除）；「邀请成员」弹窗（生成链接、展示过期时间、`Space.Compact` 复制输入框）；邀请记录（pending/accepted/revoked/expired）与撤销（仅 pending/expired） |
| `/keys` | 需要登录（owner/member 均可见，后端按角色过滤） | 租户 API Key 管理：列表（名称、等宽前缀、状态 Tag、审批 Tag（待审批/已通过/已拒绝）、模型范围、速率限制、创建者、分配对象、最近使用、创建时间；模型范围空数组显示「无法访问任何模型」，否则以 Tag 展示所选模型名；速率限制在 `rpm_limit`/`tpm_limit` 均为空时显示「不限额」，否则显示 `RPM x · TPM y`，缺项显示「不限」；名称/前缀/创建者/分配对象/速率限制/时间等文本单元格单行省略并以 title 提示全文）、状态筛选/关键字搜索/分页；「创建 Key」弹窗（名称；「可访问模型」多选下拉，选项来自 `GET /api/portal/v1/models`，支持搜索/清空并提示「不选择任何模型时，该 Key 将无法访问任何模型」，提交 `allowed_models`（空选择提交空数组=不可访问任何模型）；owner 另有可清空的「分配给成员（可选）」下拉，选项含 owner 自己，以及「RPM 限额（次/分钟，可选）」「TPM 限额（Token/分钟，可选）」输入（正整数，上限分别为 1,000,000 与 1,000,000,000，留空不提交）；提交成功后同一弹窗切换为一次性密钥视图：明文 + 复制按钮 + 「仅显示一次」警告，关闭后 state 清空、不写 localStorage、列表只显示前缀；member 创建返回 `approval_status='pending'` 时额外显示「已提交租户管理员审批，审批通过后方可使用」，owner 创建不显示）；审批列：仅 owner 对 `approval_status='pending'` 行在 Tag 旁显示紧凑「通过」「拒绝」（拒绝带 Popconfirm「确认拒绝该 Key？」，请求中 loading 防重复，成功后刷新列表并提示），member 永不显示审批按钮；操作列按权限：owner 全部操作（启用/停用、编辑、分配/取消分配、删除），member 仅自己创建的 Key 可启用/停用、编辑、删除，分配给自己的 Key（管理员创建的 Key）保留停用/启用、编辑、删除按钮但全部置灰禁用，悬停操作区提示「管理员分配的 Key 仅可查看，不能停用、编辑或删除」；分配弹窗仅提交 PATCH `{assigned_user_id}`（清空选择即取消分配）；「编辑 Key」弹窗回显名称与已选模型（「可访问模型」提示同创建弹窗），owner 额外显示并回显「RPM 限额（次/分钟，可选）」「TPM 限额（Token/分钟，可选）」输入（校验后保存 PATCH `{name, allowed_models, rpm_limit, tpm_limit}`，清空输入提交 `null`），member 编辑时仅提交 `{name, allowed_models}`；编辑/分配弹窗与删除确认均带 loading，成功后刷新列表 |
| `/recharge` | 需要登录且 `role=owner`；member 导航不显示「充值」，直达显示无权限提示且不请求数据 | 充值申请表单（金额元文本严格解析为 micro-CNY（最小单位 0.01 元）、流水号 1~128 字、备注 ≤500 字、凭证上传 ≤3 个且单个 ≤2 MiB、支持 PNG/JPEG/WEBP/PDF，提交前读为 base64）；订单列表（状态筛选、分页、待审核/已通过/已驳回 Tag）与详情抽屉（字段与凭证下载）；owner 可见本租户全部订单 |
| `/usage` | 需要登录（owner/member 均可见，后端按 Key 可见性收敛） | 仪表盘（导航「仪表盘」）：卡片标题「今日用量」，KPI 7 项顺序为 请求数/总 Token/输入/输出/缓存/成功率/平均首包（`xs=12 md=6 xl=3`，xl 下 7 项等宽铺满；缓存为缓存命中+缓存写入之和，悬停标题展示拆分；空数据为 0 并显示「暂无用量数据」），移除成本卡片、不渲染上游成本/利润；概览查询默认传今天 Asia/Shanghai（UTC+8）00:00~24:00 的 from/to 且 queryKey 含今天范围。Tabs「请求日志」「账单（按 Key）」：请求日志支持关键字/模型/状态/日期范围筛选（默认 [今天, 今天]，Asia/Shanghai，可修改/清空）、分页列表（Key 列仅展示 Key 名称，缺失时回退前缀；Token 拆分为总 Token/输入/输出/缓存，缓存为命中+写入之和）与详情抽屉（无成本列；请求字段 + 上游尝试，空态「暂无上游尝试」），账单列「消费金额」（= `cost_micro`，不展示上游成本/利润）支持按 Key/模型切换维度、日期范围筛选（默认 [今天, 今天]）与分页，空态「暂无账单数据」；详情抽屉「消费金额」标签与尝试列不展示上游成本/利润；member 只渲染后端返回的可见 Key 数据，前端不额外隐藏 |

portal 接口（`/api/portal/v1`）：`GET /auth/credential-challenge?purpose=tenant_register|member_register|portal_login`、`POST /auth/email-verification/send`、`POST /auth/register/tenant`、`GET /auth/registration-info?token=`、`POST /auth/register/member`、`POST /auth/login`、`GET /auth/me`、`POST /auth/logout`、`PUT /tenant/profile`、`GET /wallet`、`GET /tenant/members`、`DELETE /tenant/members/{id}`、`GET/POST /tenant/member-invites`、`DELETE /tenant/member-invites/{id}`、`GET/POST /recharge-orders`、`GET /recharge-orders/{id}`、`GET /recharge-orders/{id}/attachments/{attachment_id}`、`GET /models`、`GET/POST /keys`、`GET/PATCH/DELETE /keys/{id}`、`POST /keys/{id}/approve`、`POST /keys/{id}/reject`、`GET /usage/requests`、`GET /usage/requests/{request_id}`、`GET /usage/overview`、`GET /usage/report`。充值订单金额与钱包余额一律以 micro-CNY 整数传输与保存（1 元 = 1,000,000 micro），前端仅在展示/输入时按 `formatMicroCny` / `parseYuanToMicroCny`（严格字符串解析、最多两位小数、上限 1e15，禁止 `parseFloat*100`）转换为元；凭证限制为每单 ≤3 个、单个解码后 ≤2 MiB、MIME 仅 `image/png|jpeg|webp|application/pdf`。错误体沿用统一 `{error:{code,message,request_id}}`，公开端点限流超限返回 429 `too_many_requests`。

余额展示（REQ-023/REQ-035）：`GET /wallet` 返回本租户 `{balance,currency,updated_at}`（`balance` 为 micro-CNY 整数，1 元 = 1,000,000 micro）。顶栏与个人中心「钱包余额」卡片共享 `['portal-wallet']` 查询缓存（同页只请求一次）；CNY 显示 `¥{formatMicroCny(balance)}`，非 CNY 显示 `{currency} {formatMicroCny(balance)}`；充值/调账金额输入最多两位小数并换算为 micro（上限 1e15，说明文案「最小单位 0.01 元」）；更新时间格式化为 `YYYY-MM-DD HH:mm:ss`；加载或接口失败静默显示 `—`，不弹全局错误，owner 与 member 均可见。

API Key 相关：`POST /keys` 请求体 `{name, assigned_user_id?, allowed_models?, rpm_limit?, tpm_limit?}`（member 传 `assigned_user_id`、`rpm_limit` 或 `tpm_limit` 返回 400；`allowed_models` 缺省/空数组表示不可访问任何模型（deny-all），非空表示仅可访问所列模型，元素按规范名去重并校验 active 模型别名；`rpm_limit` ≤ 1,000,000、`tpm_limit` ≤ 1,000,000,000，均为可选正整数，缺省表示不限额），响应中的 `key` 明文仅此一次返回，前端只在创建成功弹窗内持有该值，关闭即丢弃；列表/详情只含 `key_prefix` 与 `secret_available`（新 Key true、旧 Key false，不返回密文/明文）；新增 `GET /keys/{id}/secret` 返回 `{id,key}`（仅 owner/创建者/被分配者可见，不可见 404，旧 Key 无密文 409 `key_secret_unavailable`，响应 `Cache-Control: no-store`），模型广场详情示例仅在选择可用 Key 时预取到组件内存，关闭抽屉即清空，不落任何存储或日志。`GET /keys?status&page&page_size&keyword` 返回 `{items,total,page,page_size}`；owner 见本租户全部，member 见「自己创建 + 分配给自己的」；列表/详情/创建/更新/审批响应均含 `allowed_models: string[]`、`rpm_limit: number|null`、`tpm_limit: number|null`、`approval_status: 'pending'|'approved'|'rejected'`、`reviewed_by: string|null`、`reviewed_at: string|null`。`PATCH /keys/{id}` 接受 `{name?, status?, assigned_user_id?: uuid|null, allowed_models?: string[], rpm_limit?: number|null, tpm_limit?: number|null}`（显式 `null` 表示取消分配/清空限额，缺省不变，限额仅 owner 可传；`allowed_models` 提供则整体替换、空数组清空为不可访问任何模型（非空为仅可访问所列模型）；member 传限额或修改非自己创建的 Key 返回 403）。门户 owner 可在创建或编辑弹窗设置/清空 RPM/TPM 限额，分配弹窗仅更新 `assigned_user_id`。`DELETE /keys/{id}` owner 可删任意本租户 Key，member 仅可删自己创建的。`GET /models` 返回当前 active 模型别名 `{items:[{id,name,owned_by,description}]}`，供门户「可访问模型」多选使用。前端权限矩阵：owner = 全部操作；member 自己创建 = 启用/停用、编辑、删除；member 仅被分配 = 只读提示。

API Key 审批（REQ-026）：owner 创建 Key 为 `approval_status='approved'`，member 创建为 `pending`；`POST /keys/{id}/approve`（pending→approved）与 `POST /keys/{id}/reject`（pending→rejected）仅 owner 可调用，成功返回更新后的 KeySummary（含 `reviewed_by`/`reviewed_at`），非 owner 403、跨租户 404、非 pending 409。门户 `/keys` 新增「审批」列：`pending` 显示橙色「待审批」、`approved` 绿色「已通过」、`rejected` 红色「已拒绝」；仅 owner 对 `pending` 行在该列 Tag 旁显示紧凑「通过」「拒绝」操作（点击通过直接调用 approve；拒绝经 Popconfirm「确认拒绝该 Key？」确认后调用 reject；请求中 loading 防重复，成功提示并刷新 `['portal-keys']`，失败展示后端错误），member 永不显示审批按钮；「操作」列保持启用/停用、编辑、分配/取消分配、删除，不再承载审批操作；member 创建成功的弹窗额外提示「已提交租户管理员审批，审批通过后方可使用」，owner 创建不显示该提示。

门户用量（REQ-043）：`GET /usage/overview?from&to` 响应含 `prompt_tokens`/`completion_tokens`/`cache_write_tokens`/`cached_input_tokens`/`total_tokens` 等聚合；未传 from/to 时后端默认 Asia/Shanghai 今天，门户前端 `shanghaiTodayRange()` 固定 UTC+8 计算今天 00:00:00.000~23:59:59.999999 UTC ISO（`from`/`to`，微秒级闭区间末端）与 DatePicker 回显用 `dayjsStart`/`dayjsEnd`，不依赖本机时区。请求日志与账单默认日期范围为今天，可修改或清空；日期筛选按 Asia/Shanghai 日界转 UTC 传入。门户 KPI、请求日志、账单与详情均不展示「成本」「上游成本」「利润」；账单与详情的消费金额列/标签取 `cost_micro`。成员/管理员数据范围由后端按 Key scope 保证，前端仅渲染后端返回结果。

门户模型列表（REQ-049）：`GET /models` 支持可选查询参数 `provider_id=<uuid>`（非法 UUID 返回 400 `invalid_request`，不存在的供应商返回空列表 200）；响应每项在既有字段外新增 `provider_id`、`provider_name` 与 `protocols`（模型对外入口协议 `entry_protocols`，默认三协议按白名单顺序输出，与上游路由目标协议解耦），并保留既有 `owned_by` 等字段。仅 `status='active'` 且当前生效版本存在路由目标的模型会出现在门户列表，无路由/无生效版本/停用模型不返回；`protocols` 为空数组仅表示已上架但无协议（前端抽屉展示「暂无支持协议」空提示）。前端模型广场点击供应商以 `provider_id` 重新请求并展示筛选 Tag/清除按钮，点击卡片打开右侧 720px 详情抽屉按 `protocols` 展示协议 curl 示例（占位网关 `https://api.example.com` 与 `sk-mf-...`）。


## 主题与品牌资产

设计令牌集中定义在 `packages/shared-ui/src/theme.ts`（`brandTokens` 与 `createBrandTheme()`，Ant Design 5 `ConfigProvider` 主题），`apps/admin/src/app/providers.tsx` 与 `apps/portal/src/app/providers.tsx` 直接复用并保留各自 `AuthProvider`；`createAppQueryClient`、`describeApiError`/`showApiError` 同样由 `@model-ferry/shared-ui` 统一提供（应用内 `app/feedback.ts` 仅作薄转发），两端 `styles.css` 维护对应 CSS 变量：主色科技蓝 `#1677E8`、辅助浅蓝 `#36C5F0`、深色/文字海军蓝 `#102B50`、白 `#FFFFFF`、页面底 `#F5F9FD`、次级文字 `#5B6B82`、低对比边框 `#E3ECF7`、12px 圆角与轻阴影。品牌蓝渐变仅用于 Logo、登录品牌块与 Dashboard Hero 等小面积区域；旧的 Indigo/金色方案已移除。

portal 视觉（REQ-028）：登录后的 portal 页面使用与登录页同系的浅蓝渐变底（`.portal-shell`），内容区透明透出，顶栏保持白色表面；`/login` 与 `/register` 共用 `.login-page` 及右上角装饰圈；顶栏水平菜单禁用 AntD 溢出折叠（所有项直接显示，窄屏可横向滚动），去下划线，选中态与 admin 一致（主色文字、600 字重、`#e8f2fe` 背景、8px 圆角）。门户顶部菜单顺序（REQ-045）为「仪表盘」→「模型广场」→「API Key」→「充值」→「成员管理」→「个人中心」（成员无充值/成员管理，仅「仪表盘」→「模型广场」→「API Key」→「个人中心」；个人中心固定最后；`/usage` 路由不变，页面标题同步为「仪表盘」；`/models` 为模型广场）。

portal 视觉（REQ-029）：`/login` 的 `.login-brand-panel` 增加与 admin 一致的装饰环（`::before` 右上圆环 + `::after` 左下模糊光晕）并将子内容置于装饰之上（`/register` 使用独立 `.register-panel`，保留既有 `.login-page` 背景与 REQ-028 装饰圈，不变）；在 `max-width: 1279px` 收紧顶栏内边距、logo 与导航间距及菜单项水平内边距，并在 1440px 以下隐藏顶栏用户区次级租户名，使 owner 五项导航在 1189/1200/1279/1280px 完整显示不裁剪，1440px 起保持原视觉，窄屏仍可横向滚动。

portal 视觉（REQ-034）：主题完全取自 LOGO 色板（主蓝 `#1677E8`、青 `#36C5F0`、深海军蓝 `#102B50`、次级文字 `#5B6B82`、页面底 `#F5F9FD`、边框 `#E3ECF7`），`ConfigProvider` 与 `styles.css` 同步：主按钮采用品牌渐变（hover/active 加深，禁用态保持既有灰化）；卡片统一白底、`#E3ECF7` 细边框、柔和阴影与 16px 圆角；KPI/钱包/公司信息卡片以克制的品牌色顶边条与品牌渐变条点缀；Tabs 激活项与下划线使用主蓝。全站表格（含 Tabs/抽屉内）统一为白色圆角表面 + `#EAF2FC` 表头（`#3D4E66` 600 字重、不换行）+ 偶数行 `#F7FAFE`/奇数行 `#FFFFFF` 斑马纹 + hover `#EFF6FF`（固定列同步）。`.mf-page` 最大宽度为 1480px（与 admin 一致）。`/keys` 表格（`keys-table`）采用固定表格布局 `tableLayout="fixed"`、`scroll={{ x: 1322 }}` 与列宽（名称 90、前缀 90、状态 60、审批 150、模型范围 240、创建者 68、分配对象 76、速率限制 168、最近使用 74、创建时间 136、操作 170），操作列不固定在右侧（无 `fixed: 'right'`）；模型范围空数组显示「无法访问任何模型」，1~2 个模型显示全部 Tag，>2 个模型显示前 2 个 Tag + `+N`（Tooltip 列出全部模型名），超长 Tag 以 `max-width` + ellipsis 收敛；表格单元格 `padding-inline: 8px`，名称/前缀/创建者/分配对象/速率限制/时间等文本单元格单行省略并用 `title` 展示全文，其中速率限制文字使用 12px 并预留 168px 列宽使 `RPM 60 · TPM 100000` 等常规数值完整展示（仅超长时省略并 title 提示）；操作/审批列内 link 按钮为紧凑样式（12px、padding-inline 2px、gap 4px），审批列容纳「待审批」Tag 与通过/拒绝按钮、操作列容纳 4 个常规按钮；表头/单元格与操作按钮均单行不换行，1568（容器 1428）/1440（容器 1328）均大于 1322 而零滚动完整展示，1280/1024 仅表格容器内横向滚动、页面整体不溢出。

品牌资产位于 `apps/admin/public/brand/` 与 `apps/portal/public/brand/`（内容一致）：

- `logo-icon.svg`、`logo-lockup-light.svg`、`logo-lockup-dark.svg`（登录与浅色侧栏使用浅色锁定版，折叠侧栏使用图标）；
- `logo-mono.svg`、`logo-mono-black.svg`、`logo-mono-white.svg`；
- 透明 PNG：`logo-icon-{32,64,128,256,512}.png`；
- `favicon.svg`、`favicon.ico`（`index.html` 已挂载，另有 `logo-icon-128.png` 作为 Apple Touch Icon）；
- `README.md`：品牌名、色值、最小尺寸（图标 32×32）、安全留白、深浅/单色用法与禁用项（禁止加星、拉伸、低对比）。

## 前端架构与体验优化（2026-12-28）

- 共享层：`@model-ferry/shared-ui` 统一品牌主题（`brandTokens`/`createBrandTheme`，portal 同步获得 Menu/Breadcrumb/Popover 等完整组件令牌）、React Query 客户端默认配置、API 错误描述/通知（`describeApiError`/`showApiError`）、`ErrorBoundary`、`SkipLink`、`useDocumentTitle` 与用量详情 `UsageErrorPanel`（解析结构化错误、展示错误码/请求 ID、折叠原始 JSON 与上游响应）；admin/portal 的 `app/providers.tsx` 与 `app/feedback.ts` 收敛为复用薄封装，避免两端主题与错误提示漂移。
- 路由与构建：admin 全部业务页与 portal 全部登录后页面使用 `React.lazy` + 布局内 `Suspense`（`FullPageLoader` 回退），登录/注册/404 保持同步直出；Vite `manualChunks` 将 `react`/`react-dom`/`react-router`、`antd`/`@ant-design`/`rc-*`/`dayjs`、`@tanstack` 拆分为独立 vendor chunk，首屏只加载当前路由页面块。
- 管理端 Dashboard：移除过时的「运营管理端建设中」与「操作审计暂未接入」占位；「最近活动」调用 `GET /api/admin/v1/audit-logs?page=1&page_size=6` 展示最近 6 条审计（动作与对象类型中文映射、加载骨架、失败重试、空态、「查看全部」跳转审计页）；「快捷入口」按角色提供租户/渠道/模型/用量日志/充值审核/系统设置/管理员账号（仅超管）与修改密码。
- 门户仪表盘：当日无调用且概览加载完成后显示可关闭的「快速开始」三步引导（创建 API Key → 准备余额（owner 可前往充值，member 提示联系管理员）→ 浏览模型广场），关闭状态存入 `localStorage`（`mf_portal_onboarding_dismissed`）。
- 无障碍与稳定性：两端布局增加 `跳到主要内容` skip link、`<main id="main-content">` 地标与路由级 `document.title`；应用根节点包 `ErrorBoundary`，渲染异常时展示可刷新兜底页而非白屏。
- 租户折扣：列表按后端 `batch_id` 聚合展示，一行展示同批次多个模型 Tag（超过 2 个折叠为 `+N` 并 Tooltip 列出其余模型）；编辑弹窗以多选回显并支持增删模型，提交 `PATCH /api/admin/v1/tenant-discounts/batches/{batch_id}`，删除按批次整批删除。
- 门户视觉修复：`.ant-btn-primary` 渐变规则排除 `.ant-btn-background-ghost`，并为「快速开始」引导卡片 ghost 按钮补充白底、`--mf-primary-strong` 文字/描边与 hover 主色填充，修复「去创建 API Key」「浏览模型广场」按钮文字与背景对比度不足；门户成员 Key 操作列对非本人创建的 Key 渲染禁用态按钮与只读 Tooltip。
- 管理端信息架构：新增「财务与账单」一级分组，收纳「充值审核」与从用量日志迁出的独立「账单报表」页（`/billing-reports`）；「租户管理」与「用户管理」合并为「租户管理」树状列表（`/tenants` 自动展开用户子行、`/users` 重定向），支持租户/用户联合搜索、租户状态筛选与用户启停。

## 共享基础设施与一致性修复（2026-12-31）

- 共享金额与时区：`@model-ferry/shared-utils` 新增 `formatMoney(micro, currency, {precision=2, trim, symbol, rounding})`、`formatMoneyExact`、`currencySymbol` 与 Asia/Shanghai 日期区间/展示函数（`shanghaiTodayRange`/`shanghaiRecentRange`/`shanghaiDayRange`/`formatDateTimeShanghai`）；admin 与 portal 的成本/费用汇总统一带币种符号、2 位四舍五入，单价/精确值最多 6 位，日期筛选与列表时间统一 UTC+8；旧 `formatMicroCny`/`parseYuanToMicroCny` 保留兼容。
- 共享 HTTP/凭证：`@model-ferry/shared-http` 增加默认 30s 超时（`timeoutMs` 可覆盖）、`httpClient.download`（blob 下载 + 统一 401/ApiError）、`fetchAllPages`（最多 2000 项截断提示）与 `createCredentialCrypto`（admin/portal WebCrypto 凭证信封收敛为薄封装）；两端充值凭证/附件下载不再绕过统一客户端，全量选项使用分页拉取。
- 复制与 Query：`@model-ferry/shared-ui` 新增 `copyText`/`useCopyToClipboard`/`CopyButton`（Clipboard API 失败降级 `execCommand` 并返回可见失败提示）；Query 默认 `staleTime: 30s`，主要分页列表使用 `keepPreviousData`。
- 管理端：新增独立 `/providers` 页面（`渠道与模型` 分组，`provider:read`，财务角色可达），设置页只保留基础设置/配置版本；权限门控统一读取 `*:read`/`*:manage`（空权限数组不回退角色矩阵）；调账会话自动 UUID 幂等键；路由目标批量保存/删除调用 `PUT /models/{alias_id}/targets/batch`；通知中心展示待审核充值；渠道行支持真实连通性测试；模型别名行提供「路由配置」跳转；报表支持 CSV 导出；基础设置增加充值收款信息；仪表盘/报表错误态与北京时间统计、金额格式统一；深链登录回跳、抽屉分页重置、审计详情按钮、租户树展开保持与筛选状态同步。
- 门户端：登录/注册/充值读取 `public-config`（注册关闭直接提示、充值展示收款账户与说明）；邀请校验区分 4xx 无效与网络/5xx 重试；用量类型按后端脱敏 DTO 收敛（无内部成本/折扣/渠道/上游字段，详情仅展示结算汇率）；仪表盘三路查询有错误/重试/`—` 失败态，引导按 `tenantId:userId` 存储且仅在无 Key、今日 0 请求时展示；模型广场补 Gemini curl、协议/能力筛选、原币价格/上下文排序、键盘可达与审批 Key 过滤；API Key 列表按需复制完整 Key、创建必选模型、成员下拉全量加载；充值展示用户备注并导出账单 CSV；移动端仅隐藏账号文案保留头像菜单。
- 历史模型筛选：admin/portal 请求日志与账单的模型选项改由 `GET /api/{admin,portal}/v1/usage/models` 提供，不再依赖已上架模型或当前页。

## 构建与部署

```powershell
cd frontend
npm ci
npm run typecheck
npm run lint
npm run test:admin
npm run build:admin
npm run test:portal
npm run build:portal
```

构建产物在 `apps/admin/dist/` 与 `apps/portal/dist/`，包含 `index.html` 与 `assets/` 下的哈希静态资源。生产环境将 `dist/` 交给静态服务器，并把 `/api/admin/v1`（admin）与 `/api/portal/v1`（portal）反向代理到 `mf-admin`；若 API 使用其他源，在构建前设置 `VITE_API_BASE_URL`。前端使用 HTML5 History 路由，静态服务器需把未知的非资源路径回退到 `index.html`（`/api` 路径除外）。

本地验证生产构建：

```powershell
npm run build:admin
npm run preview:admin
```

## 质量与测试

- `npm run typecheck`：严格的 TypeScript 检查，包含测试与 Vite 配置。
- `npm run lint`：ESLint flat config，开启 typescript-eslint、react-hooks、`no-console`（禁止 `console.log`）、`no-debugger` 与未使用变量检查。
- `apps/admin/vite.config.ts` 全局 `testTimeout: 60000` 且 `maxWorkers: '50%'`（限制并行 worker 避免重型 AntD 用例 CPU 争用超时）；慢用例优先 `userEvent.setup({ delay: null })` 或 `fireEvent`，短超时重型用例统一至少 60s（`req020` 90s、`req042` 120s）。
- `npm run test:admin`：Vitest + jsdom + Testing Library，在 `fetch` 边界 mock 后端并使用真实 WebCrypto 加解密信封，共 115 条测试（覆盖 REQ-035/036/039/040/042/044/045/047/048/055/056/057/058/059/060 及租户折扣批次聚合、租户-用户树等）：
  1. 登录失败展示后端 message、错误码与 request_id，按钮恢复；随后成功写入 token 并进入仪表盘；
  2. 未登录守卫重定向 `/login`，已有 token 通过 `/auth/me` 恢复用户并离开登录页；
  3. 登出请求携带 Bearer，清理 token、用户与 React Query 缓存后回到登录页；
  4. 管理员账号菜单仅超级管理员可见，普通管理员深链显示 403 且不请求账号列表，未登录跳转 `/login`；
  5. 超级管理员列表默认分页、翻页、关键字搜索与空态；
  6. 普通管理员从顶栏修改密码，校验当前/新/确认密码并在成功后保持登录；
  7. 超级管理员侧栏分组导航、面包屑、导航搜索跳转与通知空态；
  8. 普通管理员 Dashboard 展示真实会话状态、最近活动（分页审计接口，条目/空态/失败重试）与角色感知快捷入口（不暴露超级管理员入口），可从快捷入口打开共享修改密码弹窗；
  9. WebCrypto 信封以 `challenge_id` 为 AAD 且篡改后无法解密；
  10. WebCrypto 不可用时拒绝登录且不发送请求；
  11. 管理员创建与重置密码只提交加密信封，登录/改密请求体不含明文密码；
  12. 金额最小单位格式化为元（REQ-035 起为 micro-CNY：1 元 = 1,000,000 micro，展示两位小数/千分位）；
  13. 账本抽屉只读展示流水与分页；
  14. 钱包页只读展示余额且无余额修改入口；
  15. REQ-017 管理端收敛：租户管理页以树状列表合并租户（父行）与用户（子行），无新建租户/新建用户/成员抽屉入口，用户启停仅 PATCH `{status}`，侧栏无单独「用户管理」菜单且 `/users` 重定向 `/tenants`；
  16. 停用租户前展示连带禁用与手动禁用不受影响的固定确认文案；
  17. 启用租户弹窗默认只勾选租户禁用连带成员，提交所选恢复 id（含 `restore_user_ids`）；
  18. 租户树用户子行以标签展示手动禁用与租户禁用连带原因；
  19. REQ-008 充值审核页：通过确认弹窗发送 JSON 对象 `{}`，驳回备注为空时拦截、填写后提交 `{review_remark}`；
  20. REQ-008 调账弹窗：金额非零/合法性、原因必填与幂等键长度校验，提交负向金额（元转分）并刷新提示；
  21. REQ-019 租户 Key 抽屉：只读展示租户 API Key 且无创建/删除/分配入口，启停开关仅 PATCH `{status}` 并刷新；
  22. REQ-009 渠道/供应商表单：渠道表单拦截越界权重与非法 `base_url`，供应商表单（`/settings` 供应商 Tab）拦截非法供应商标识 `code`；
  23. REQ-009 渠道密钥池：列表只显示 `••••`+末 4 位且不渲染 secret，创建密钥请求体包含 `secret`，连通性测试显示占位提示。
  24. REQ-010 模型别名表单：拦截必填与非法字符（空格/`!`），归属方必选供应商；
  25. REQ-010 价格配置抽屉：模型列表「价格配置」打开抽屉后拦截负值并展示微单位辅助文案 `1000000 = 1 单位/百万 token`；
  26. REQ-010 分组列表展示倍率 `1.2×`/`0.8×`，新建分组提交时换算为万分比整数（1.5 → 15000，0.8 → 8000）；
  27. REQ-010 模型行「路由目标」跳转 `/route-targets` 独立页并按 URL `alias_id` 预选模型，展示渠道名/上游模型/协议与空态。
  28. REQ-011 仪表盘用量 KPI：空数据渲染 0 与「暂无用量数据」，卡片标题保持「用量概览（近 7 天）」/「UTC 日界」且 overview 请求显式携带最近 7 个 UTC 自然日 `from/to`（非今天默认）；
  29. REQ-011 `/usage-logs`：仅请求日志（无 Tabs）、关键字/模型筛选发送查询参数与请求空态；`/billing-reports` 独立页默认/模型筛选查询参数、面包屑与账单空态；
  30. REQ-011 请求详情抽屉：展示请求字段与上游尝试。
  31. REQ-012 审计日志页：空态、动作/对象类型筛选发送查询参数；
  32. REQ-012 系统设置基础 Tab：加载默认值、超级管理员保存参数，普通管理员隐藏保存并禁用表单；
  33. REQ-012 配置版本 Tab：最新 revision 卡片、版本行与「网关节点未接入（Phase 3）」说明。
  34. REQ-020/027 供应商表单无认证配置与重置按钮（仅 code/name/status/remark，payload 不含 `auth_config`）；渠道新增/编辑弹窗无供应商选择且无认证配置区块（不提交 `auth_config`），创建提交 `initial_secret` 后默认认证为 Bearer/`Authorization`/`Bearer `，行内认证配置可正常打开；
  35. REQ-027 渠道列表「认证配置」：未配置默认 Bearer/`Authorization`/`Bearer `，保存 PATCH `auth_config` 并刷新，重新打开回显，可切回 Bearer 并删除额外 Header；
  36. REQ-027 渠道认证配置弹窗无 Query 选项，额外 Header 重名校验拦截；
  37. REQ-039 前端：模型别名归属方为供应商下拉并提交/回显 `provider_id`（不提交 owned_by）、渠道表单无供应商且不提交认证配置、供应商表单无认证配置、路由目标独立页渠道下拉仅列 active 渠道且不显示供应商、`/models` Tabs 仅模型别名/分组且无用量映射 Tab、`/settings` Tabs 无计费项且含供应商、侧栏「计费项」归入「用量计费」、`/channels` 无供应商 Tab。
  38. REQ-035 计费配置面：micro-CNY 工具边界、价格新结构弹窗（档位/关联时段规则/动态计量项与校验）、dimensions/多条件档位与 schedule_id 往返、计费项页面（`BillingItemsTab`）的计量项 CRUD/启停/删除、汇率与计费设置（校验/保存/节假日增删/普通管理员只读）、租户分组下拉提交。
  39. REQ-036 管理端计费试算：价格配置抽屉「价格试算」打开抽屉提交 usage JSON 与 request/response/protocol/requested_at/fx_override（无供应商参数），展示明细表、合计、协议、汇率、档位/时段规则、flags、mapping_misses/warnings；400 错误展示后端 message/错误码/请求 ID；非法 JSON 前端拦截不发送请求。
  40. REQ-036 `/models` Tabs 移除计费项与用量映射并保留模型别名/分组（不再包含路由目标/价格 Tab）。
  41. REQ-036 `/settings` 不含计费项 Tab，侧栏含「计费项」菜单且 `/billing-items` 独立页面可加载计量项列表。
  42. REQ-040 协议维度配置：路由目标独立页上游协议多选默认 `openai_chat` 并按选择顺序提交、列表协议列展示 Tag；渠道「各协议 Base URL（可选覆盖）」动态行提交与编辑回显 `protocol_base_urls`；试算抽屉协议下拉（空不传、选择后提交 `protocol`）与响应协议展示；基础设置两个门户开关同一行且保存有效；汇率设置默认汇率源 URL placeholder/说明。
  43. REQ-044 时段规则库：「定价与限流」菜单下独立 `/billing-schedules` 页面、时段规则列表（名称/时区/规则摘要/使用模型数/更新时间/操作）、DeepSeek 分时预设一键填充与提示、新建/编辑提交与删除被引用 409 友好提示、普通管理员只读无按钮；价格弹窗启用时段规则开关/下拉校验/提交 schedule_id/编辑回显/关闭提交 null 且无内嵌编辑器；价格列表展示「时段规则」列（规则名或「不使用」）。
  44. REQ-045 模型管理 IA 重构：侧边栏 租户与财务/用量计费分组及 渠道管理/模型管理/路由目标/计费项、/models 标题与 模型别名/分组 Tabs、上架状态 Tooltip 与能力摘要（含思考模式）、模型能力表单回显/校验/默认与完整字段提交、价格配置抽屉空态新建/币种仅 CNY-USD/保存/试算、/route-targets 预选/筛选/新建/编辑/删除、计费项独立页映射抽屉 7 标准协议 CRUD/JSON 校验/只读权限、渠道新增/编辑弹窗无认证配置；
  45. REQ-042 模型版本管理：模型列表「当前版本/版本数」、版本管理抽屉列表（含创建时间/激活时间）/新建版本复制（默认勾选，取消提交 `copy_from_version_id: null`）/切换生效 Popconfirm 确认与历史保留提示/编辑描述且弹窗操作 0 console error；价格配置抽屉版本切换、非生效版本提示、历史版本价格查看编辑（PATCH 不含 `version_id`）与按版本试算（请求带 `version_id`、响应展示版本）；路由目标列表版本列（version + 生效/停用 Tag）、版本筛选、新建选版本（默认生效，可切换）与编辑版本只读及 subtitle「生效版本存在路由目标即视为已上架」；模型别名创建强提示/前端转小写、编辑名称禁用且 PATCH 不含 `name`、弹窗 `width=760`/能力区三行两列/思考模式区（默认开+high、关闭禁用并提示、映射说明）/描述最后/新建默认 tokens（1000000/128000）与编辑回显默认；价格表单档位编辑器（顶部匹配说明、条件档位 key+添加/删除条件+上移/下移/删除档位、固定默认档无添加条件/条件行/删除键、条件档位 long-context(context>272000)+默认档 short-context 保存提交正确 `tier_scheme` 与价格键）与元单位价格输入（元回显去尾零、输入 3→3000000 micro、0.5→500000 micro、1.6→1600000 micro、最多 6 位小数校验与前缀「售价（default）· 元/成本（default）· 元」、试算展示 short-context 档位）；渠道弹窗字段顺序（首个密钥在权重前、权重与状态同行、备注最后）；菜单分组「租户与财务」「用量计费」（用量日志+计费项）、`/billing-items` 独立页、系统设置无计费项 Tab。
  46. REQ-046 模型推理强度多选：模型弹窗推理强度为 `Select mode="multiple"`（5 档 low/medium/high/xhigh/max，创建默认全选、编辑回显所选、多选切换/取消、空选阻止提交并提示、关闭思考模式禁用并提示「关闭后不启用推理」、映射与回退说明）；创建按所选集合提交 `reasoning_efforts`（不含 `reasoning_effort`），编辑 PATCH 保留所选集合；列表摘要与门户模型广场展示多选推理强度（`思考:开·low/high/max`/`思考:关`、`推理强度：low/high/max`）；相关测试与 API 类型同步。
  47. REQ-048 用量映射标准协议与模型管理 Tab 移除：`/billing-items` 计费项列表展示 `video_output_tokens`（视频输出）、映射抽屉仅展示 7 个标准协议行并忽略厂商协议模板、映射配置/启用状态按 API 映射显示、新增/编辑弹窗协议下拉仅 7 个标准协议；`/models` Tabs 仅「模型别名」「分组」且无「用量映射」入口；相关测试 0 console.error。
  48. REQ-047 模型版本删除与零版本兼容：版本管理抽屉每行「删除」按钮（危险色）+ Popconfirm（非生效版本「删除版本 X？该版本下路由与价格将一并删除」、生效版本且有剩余版本「删除生效版本 X？将自动切换到剩余最新版本」、最后一个版本「删除最后一个版本 X？删除后模型将变为无版本（未上架，门户不可见）」），确认后调用 `DELETE /api/admin/v1/models/{alias_id}/versions/{version_id}`、立即从版本缓存移除并刷新版本/模型别名/路由目标/价格缓存；零版本时版本抽屉显示 Empty 空态并可新建首个版本（复制复选框禁用且默认不勾选，不引用已删除版本/过期 `alias` 快照，`copy_from_version_id: null`，首个版本自动生效并刷新列表）；删除最后一个版本后不关闭抽屉直接新建版本同样不携带已删除 id（BUG-052 回归）；模型列表当前版本为空显示「未设置（0 个版本）」；价格配置抽屉与路由目标页在无版本时显示「该模型暂无版本，请先在版本管理中创建版本」，不请求价格列表、禁用新建路由目标/版本选择；相关测试 0 console.error。
  49. REQ-055 映射抽屉区分「不适用/未映射」：仅预置计费项（7 标准协议模板 items 并集 + 官方无字段预置项 `image_input_count`/`video_input_seconds`/`video_output_seconds`）在无映射行且当前协议模板不含该项时显示「不适用」（Tooltip 官方标准协议 usage 无对应字段，可按需新增自定义映射），预置项模板含该项但无映射行或自定义计费项无映射行显示「未映射」；两者映射配置列均为 `—` 且操作列保留「新增映射」；相关测试 0 console.error。
  50. REQ-041 模型对外协议：模型表单「对外协议」多选（OpenAI Chat / OpenAI Responses / Anthropic Messages / Gemini generateContent；创建默认四协议全选、编辑回显已选子集、清空后阻止提交并提示「请至少选择一种对外协议」、勾选后按固定顺序提交规范化 `entry_protocols`）；列表能力摘要展示对外协议 Tag（未启用协议不显示）；创建/PATCH 请求体均含 `entry_protocols`。
  51. REQ-038 管理端用量请求详情：抽屉保留请求信息/价格快照/原始用量/上游尝试，新增「扣费明细」表（计量项/别名/数量/单位/档位/单价/定价币种金额/市场折算/实扣/换汇成本/成本/时间规则与倍率/分组倍率/汇率/mapping_miss/错误）、「链路与错误」（供应商/渠道/上游模型/Trace ID/上游请求 ID/入口与上游协议/模型版本/版本 ID/错误分类/HTTP 状态/上游错误 JSON）与「性能」（首包/上游首包/总耗时/上游耗时/排队/尝试次数/流式/输出 TPS/网关节点/启动时并发/perf JSON），上游尝试表补充上游首包/排队/尝试性能；`req011.test.tsx` 同步夹具与断言，新增 `req038.test.tsx` 覆盖 items/新字段渲染且 0 console.error。
  51. REQ-058 路由目标改抽屉与按渠道配置协议：`RouteTargetFormDrawer`（宽 800）替换旧弹窗，创建支持动态渠道行（渠道/上游模型/上游协议/优先级/权重，新增行优先级上一行 +1），按行顺序逐条 POST；每行按模型 `entry_protocols` 与所选上游协议实时展示「协议变换预览」（`透传` 绿色 / `归一化` 橙色 Tooltip 与首个上游协议转换目标，未选协议提示「请选择上游协议」，模型对外协议子集仅展示对应协议）；编辑加载该版本全部路由目标为渠道行（含已有标识），提交按差异执行 PATCH/POST/DELETE 并刷新缓存；校验至少一行、每行必填、至少一个上游协议、同版本 `channel_id + lower(upstream_model)` 不可重复；相关用例 0 console.error。
  52. REQ-059 路由目标归一化目标上游协议可选：抽屉渠道行新增 `normalize_targets` 状态，协议变换预览对入口协议不在行 `protocols` 的「归一化」项渲染目标上游协议下拉（选项为该行已选上游协议，默认首个协议，改选实时更新预览与提交值；行协议变更时清理失效映射；未选协议提示「请选择上游协议」），提交前仅保留非透传入口协议映射并在创建/编辑 POST/PATCH 携带 `normalize_targets`；编辑回显 API 返回的 `normalize_targets`，`targetChanged` 纳入归一化映射比较，仅变化行 PATCH；全支持渠道无下拉且 `normalize_targets` 为 `{}`；`req039/040/042/045` 断言同步，`req058` 新增归一化目标选择、协议变更清理、编辑回显与差异 PATCH 用例，相关用例 0 console.error。
  53. REQ-060 路由目标列表按模型+版本聚合：同一 `alias_id + version_id` 的多条路由目标合并为一行（渠道列去重保序 Tag 不含 base_url、协议并集按白名单顺序、优先级/权重去重升序 ` / ` 连接且相同显示单值、更新时间取最大），不同模型或版本分别成行；点击编辑打开抽屉并请求该版本全部路由目标；删除 Popconfirm 文案含组内路由数量，确认后逐条 `DELETE` 并刷新列表；模型/版本筛选、关键字搜索、空态与加载失败正常；`req060.test.tsx` 新增聚合/编辑/删除/筛选/空态/失败用例，`req045` 列表断言同步为聚合行，相关用例 0 console.error。
  61. 角色权限（REQ-061）：新增运营/财务角色（管理员账号表单可选、角色 Tag 区分），`roles-permissions.test.tsx` 覆盖运营/财务菜单可见性、财务数据脱敏展示、租户只读/渠道成本折扣/模型价格/折扣/汇率/时段权限、运营禁用财务页面与财务禁用运维/系统页面 403；`discount-rules-nav.test.tsx` 覆盖折扣规则独立页导航。
  54. 租户折扣批次聚合：同批次多模型展示为一行（多个模型 Tag，>2 折叠 +N + Tooltip），列表分页按批次数显示；编辑弹窗多选回显并支持增删模型、提交 `PATCH /api/admin/v1/tenant-discounts/batches/{batch_id}`；删除 Popconfirm 提示含模型数量并调用整批 `DELETE`；`tenant-discounts.test.tsx` 覆盖单行聚合、多选编辑回显与整批删除确认。
### portal 布局重构（租户视角，当前实现）

- 侧边栏导航：工作台（仪表盘）、用量分析（请求日志、用量账单）、模型与访问（模型广场、API Key）、财务与团队（owner：充值、成员管理）、账户（个人中心）；顶栏展示页面上下文、账户余额/快捷充值（owner）、用户信息与退出登录。
- 路由：`/usage` 仪表盘（默认落地）、`/requests` 请求日志、`/bills` 用量账单；原仪表盘 Tabs 已拆为独立菜单页。
- 仪表盘：统一 7 项指标卡（请求数、平均 RPM、Tokens、平均 TPM、缓存命中率、实际费用、平均首包），右上角周期筛选默认今日，支持今日/近一周/近一个月/近半年/近一年；含调用趋势折线图、资源消耗柱状图（Token/消费切换）、模型 Top 5 与 API Key Top 5 表格；不渲染上游成本与利润。
- 请求日志：统一筛选表单（关键词/模型/状态/时间范围 + 重置/搜索），点击搜索总是应用全部草稿条件并刷新（条件不变也刷新）；日期快捷预设今天/近 7 天/近 30 天；Token 列顺序为 输入 Tokens / 输出 Tokens / 缓存 Tokens / 总 Tokens。
- 其他页面：API Key/成员搜索在条件不变时也刷新；充值页双栏（申请表单 + 充值说明）；个人中心两栏（账号信息 + 钱包余额，公司信息通栏）；模型广场增加搜索与结果数；全局卡片/筛选栏/表格视觉统一。

- `npm run test:portal`：Vitest + jsdom + Testing Library 共 59 条测试（覆盖 REQ-035/043/045/049/056/057 等）：
  1. 租户注册表单不展示公司信息、校验显示名/邮箱/验证码/密码与确认密码，并仅提交加密凭证信封（含 WebCrypto 往返解密）；
  2. 邀请链接有效时预填只读邮箱，无效时提示并隐藏表单；
  3. owner 可生成邀请链接并复制，member 访问成员管理提示无权限且不请求数据；
  4. REQ-008 金额工具：`formatMicroCny` 千分位与两位小数、`parseYuanToMicroCny` 严格字符串解析（1 元=1_000_000 micro、最多两位小数/负数/非法输入/1e15 上限）；
  5. REQ-008 充值表单：金额与流水号校验、超大凭证拒绝（>2 MiB），以及金额 1000.00 提交为 1_000_000_000 micro（最小单位 0.01 元）；
  6. REQ-019 创建 Key 成功后在同一弹窗展示一次性密钥并可复制，关闭后列表仅显示前缀且明文不进入 DOM/localStorage；
  7. REQ-019 角色操作矩阵：owner 拥有全部操作，member 仅自己创建的 Key 可操作；分配给自己的 Key（管理员创建）操作按钮置灰禁用并显示只读 Tooltip；member 创建弹窗无分配下拉、owner 有；
  8. BUG-023：`/keys` 同时挂载分配与编辑弹窗（fallback key 分别为 `assign-none`/`edit-none`）时不产生 duplicate-key console error；
  9. REQ-011 `/usage`：member 可见 KPI、请求行与「账单（按 Key）」空态，导航含「仪表盘」。
  10. 本地调试发送验证码请求携带 `purpose` 与邮箱，展示返回的 `dev_code` 并进入 60 秒重发倒计时；
  11. 租户 owner 在个人中心编辑公司信息后刷新顶栏租户名，提交 `PUT /tenant/profile` 完整字段；
  12. REQ-022 成员导航不显示充值，保留仪表盘/模型广场/API Key/个人中心；
  13. REQ-022 成员直达 `/recharge` 显示无权限且不请求充值订单；
  14. REQ-022 owner 导航显示充值并可正常进入充值页加载订单列表；
  15. REQ-023 owner 与 member 登录后顶栏与个人中心均展示 `¥123.45`；
  16. REQ-023 零余额显示 `¥0.00` 且个人中心展示格式化后的更新时间；
  17. REQ-023 钱包接口 500 时顶栏与个人中心降级为 `—`、无 console error，且共享查询只请求一次；
  18. REQ-028/REQ-040/REQ-045 owner 顶栏直接渲染仪表盘/模型广场/API Key/充值/成员管理/个人中心 6 项且顺序固定、无溢出折叠项；
  19. REQ-028/REQ-040/REQ-045 member 顶栏直接渲染仪表盘/模型广场/API Key/个人中心 4 项且顺序固定、无溢出折叠项；
  20. REQ-024 创建 Key 选择模型时请求体携带 `allowed_models` 且列表「模型范围」展示模型 Tag；
  21. REQ-024/REQ-031 创建 Key 不选择模型时提示「不选择任何模型时，该 Key 将无法访问任何模型」、请求体 `allowed_models=[]` 且列表显示「无法访问任何模型」；
  22. REQ-024 编辑 Key 回显当前模型，PATCH 提交 `name` 与 `allowed_models` 并刷新列表，重开回显新范围。
  23. REQ-025 owner 编辑弹窗校验 RPM/TPM 限额并 PATCH 提交 `rpm_limit`/`tpm_limit`，重开回显，清空提交 `null`；
  24. REQ-025 列表展示「不限额」与 `RPM x · TPM y`，owner 创建携带限额，member 创建/编辑弹窗无 RPM/TPM 字段且 PATCH 不带限额。
  25. REQ-032 普通成员行显示「移除」操作，owner 行不显示；
  26. REQ-032 确认移除触发 `DELETE /api/portal/v1/tenant/members/{id}`、刷新成员列表并提示「成员已移除」；
  27. REQ-032 取消移除不调用 DELETE 且成员保留。
  28. REQ-026 member 创建 Key 后弹窗提示待审批、列表展示待审批且无审批按钮；
  29. REQ-026 owner 对 pending 行通过/拒绝（拒绝需 Popconfirm 确认），调用 approve/reject 并刷新列表；
  30. REQ-026 owner 创建的 Key 直接已通过且无审批操作与待审批提示；
  31. REQ-035 门户 micro-CNY 工具最小 0.01 元与安全整数上限边界；
  32. REQ-045 模型广场展示已上架模型能力信息（含思考模式/推理强度）与成员菜单顺序（无 console error）；
  33. REQ-045 模型广场无已上架模型时展示空态；
  34. REQ-045 模型广场加载失败展示错误态；
  35. REQ-049 模型广场卡片展示供应商与支持协议，点击供应商仅请求 `provider_id` 过滤且不打开抽屉，再次点击同供应商或「清除筛选」恢复全部；
  36. REQ-049 点击卡片打开详情抽屉展示模型详情与三种官方协议 curl 示例（端点/请求头/模型名/复制），复制提示出现后可立即关闭抽屉、关闭后恢复列表且 0 console.error；
  37. REQ-049 详情抽屉对未内置模板的协议提示「该协议请求示例待补充」，对空协议展示「暂无支持协议」。
  38. REQ-043 `shanghaiTodayRange` 固定 UTC+8 计算今天并覆盖 UTC 15:59:59.999999/16:00:00 跨日边界（上海次日 00:00）；
  39. REQ-043 仪表盘「今日用量」7 卡片顺序与布局（`xs=12 md=6 xl=3`）、无成本卡片与上游成本/利润、overview 与请求列表默认带今天 from/to、DatePicker 默认 [今天, 今天]、请求日志无成本列且 0 console.error；
  40. REQ-043 账单与请求详情展示「消费金额」（`cost_micro`）且不渲染上游成本/利润，账单默认今天范围；
  41. REQ-043 成员与管理员分别只渲染后端返回的可见范围数据且 0 console.error。

本阶段不包含 Playwright/E2E、i18n 语言切换、主题切换或前端 CI 流水线。portal 开放注册/邀请/登录、充值申请与 admin 充值审核/调账的真实后端联调、浏览器 E2E 由 QA/BA 验收覆盖。
