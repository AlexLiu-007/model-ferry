import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import type { ReactNode } from 'react';
import { expect, it, vi } from 'vitest';
import type { GroupSummary } from '../api/groups';
import type { ReasoningEffort } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import type { SettingsResponse } from '../api/settings';
import type { TenantRecord } from '../api/tenants';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AuthContext } from '../auth/AuthContext';
import { BillingItemsTab } from '../features/billing/BillingItemsTab';
import { PriceForm } from '../features/models/PriceForm';
import { TenantFormModal } from '../features/tenants/TenantFormModal';
import { UsageMappingsTab } from '../features/models/UsageMappingsTab';
import { FxSettingsTab } from '../features/settings/FxSettingsTab';
import { formatMicroCny, parseYuanToMicroCny } from '../utils/money';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-035' }
  });

const renderWithProviders = (
  ui: ReactNode,
  user?: {
    id: string;
    username: string;
    email: string;
    display_name: string;
    role: 'admin' | 'super_admin';
    status: string;
    created_at: string;
  }
) =>
  render(
    <AppProviders queryClient={createAppQueryClient()}>
      {user ? (
        <AuthContext.Provider
          value={{
            user,
            initializing: false,
            login: async () => undefined,
            logout: async () => undefined
          }}
        >
          {ui}
        </AuthContext.Provider>
      ) : (
        ui
      )}
    </AppProviders>
  );

const chooseOption = async (ariaLabel: string, optionTitle: string) => {
  fireEvent.mouseDown(screen.getByRole('combobox', { name: ariaLabel }));
  const options = await screen.findAllByTitle(optionTitle);
  const optionElements = options.filter((element) =>
    element.classList.contains('ant-select-item-option')
  );
  const visible = optionElements.filter(
    (element) => !element.closest('.ant-select-dropdown-hidden')
  );
  const option =
    visible[visible.length - 1] ??
    optionElements[optionElements.length - 1] ??
    options[0];
  fireEvent.click(option);
};

const confirmPopover = async (title: string) => {
  const titleElement = await screen.findByText(title);
  const popover = titleElement.closest('.ant-popover');
  if (!popover) {
    throw new Error('popconfirm not found');
  }
  const buttons = within(popover as HTMLElement).getAllByRole('button');
  fireEvent.click(buttons[buttons.length - 1]);
};

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin' as const,
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const superAdmin = { ...adminUser, role: 'super_admin' as const };

const alias = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'openai',
  description: '',
  status: 'active' as const,
  target_count: 0,
  is_listed: false,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  input_modalities: ['text'] as ('text' | 'image' | 'audio' | 'video')[],
  output_modalities: ['text'] as ('text' | 'image' | 'audio' | 'video')[],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: [
    'low',
    'medium',
    'high',
    'xhigh',
    'max'
  ] as ReasoningEffort[],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const billingItem = {
  id: 'bi-1',
  code: 'text_input',
  name: '文本输入',
  unit: 'token' as const,
  category: 'input' as const,
  description: '',
  status: 'active' as const,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const settingsResponse: SettingsResponse = {
  items: [
    {
      key: 'fx_markup',
      value: { default_bp: 200, by_currency: { USD: 300 } },
      type: 'json',
      description: '汇率换算成本加价',
      default_value: { default_bp: 200, by_currency: {} },
      updated_by: null,
      updated_at: null
    },
    {
      key: 'fx_provider_url',
      value: 'https://fx.example.com/rates.json',
      type: 'string',
      description: '汇率源 URL',
      default_value: '',
      updated_by: null,
      updated_at: null
    },
    {
      key: 'fx_refresh_seconds',
      value: 600,
      type: 'int',
      description: '刷新周期',
      default_value: 600,
      updated_by: null,
      updated_at: null
    },
    {
      key: 'fx_stale_seconds',
      value: 3600,
      type: 'int',
      description: '过期阈值',
      default_value: 3600,
      updated_by: null,
      updated_at: null
    },
    {
      key: 'fx_manual_rates',
      value: { USD: 7.1 },
      type: 'json',
      description: '手动汇率覆盖',
      default_value: {},
      updated_by: null,
      updated_at: null
    }
  ]
};

it('micro-CNY 金额工具边界：1 元=1,000,000 micro、两位小数与上限', () => {
  expect(formatMicroCny(0)).toBe('0.00');
  expect(formatMicroCny(10_000)).toBe('0.01');
  expect(formatMicroCny(1_000_000)).toBe('1.00');
  expect(formatMicroCny(1_000_000_000_000_000)).toBe(
    '1,000,000,000.00'
  );
  expect(formatMicroCny(-10_000)).toBe('-0.01');
  expect(formatMicroCny(Number.POSITIVE_INFINITY)).toBe('--');

  expect(parseYuanToMicroCny('1')).toBe(1_000_000);
  expect(parseYuanToMicroCny('0.01')).toBe(10_000);
  expect(parseYuanToMicroCny('100.50')).toBe(100_500_000);
  expect(parseYuanToMicroCny('-12.34')).toBe(-12_340_000);
  expect(parseYuanToMicroCny('1000000000')).toBe(1_000_000_000_000_000);
  expect(parseYuanToMicroCny('1000000000.01')).toBeNull();
  expect(parseYuanToMicroCny('0.001')).toBeNull();
  expect(parseYuanToMicroCny('1e3')).toBeNull();
  expect(parseYuanToMicroCny('abc')).toBeNull();
});

it('价格新结构弹窗回显档位/时段规则/计量项并校验后按元输入换算 micro 提交', async () => {
  const record: ModelPriceSummary = {
    id: 'price-1',
    alias_id: 'alias-1',
    alias_name: 'gpt-4o',
    version_id: 'ver-1',
    version: 'v1',
    is_active_version: true,
    currency: 'USD',
    tier_scheme: {
      levels: [
        { key: 'base', when: { context: '<=272000' } },
        { key: 'long', when: {} }
      ]
    },
    schedule_id: 'sched-1',
    schedule_name: 'DeepSeek 分时（工作日高峰）',
    schedule: {
      timezone: 'Asia/Shanghai',
      holiday_calendar: '',
      rules: [
        {
          key: 'peak',
          when: { days: 'mon-fri', time: '09:00-18:00' },
          multiplier_bp: 12000,
          applies_to: 'both'
        },
        { when: {}, multiplier_bp: 10000, applies_to: 'both' }
      ]
    },
    items: [
      {
        id: 'item-1',
        item_code: 'text_input',
        per_units: 1000000,
        prices: { base: 1500000, long: 3000000 },
        cost_prices: { base: 800000, long: 1600000 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ],
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  const onSubmit = vi.fn().mockResolvedValue(undefined);

  renderWithProviders(
    <PriceForm
      record={record}
      alias={alias}
      billingItems={[billingItem]}
      schedules={[
        {
          id: 'sched-1',
          name: 'DeepSeek 分时（工作日高峰）',
          description: '',
          timezone: 'Asia/Shanghai',
          holiday_calendar: '',
          rules: [],
          used_by_count: 1,
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        }
      ]}
      submitting={false}
      onSubmit={onSubmit}
    />
  );

  expect(await screen.findByLabelText('档位键 1')).toHaveValue('base');
  expect(screen.getByLabelText('默认档键')).toHaveValue('long');
  expect(screen.getByLabelText('档位条件值 1-1')).toHaveValue('272000');
  expect(screen.getByRole('switch', { name: '启用时段规则' })).toBeChecked();
  expect(
    screen.getByRole('combobox', { name: '时段规则' })
  ).toBeInTheDocument();
  expect(screen.getByTitle('DeepSeek 分时（工作日高峰）')).toBeInTheDocument();
  expect(screen.queryByLabelText('时段规则键 1')).not.toBeInTheDocument();

  const saleBase = screen.getByLabelText('售价 base 1');
  expect(saleBase).toHaveValue('1.5');
  expect(screen.getByLabelText('成本 base 1')).toHaveValue('0.8');
  fireEvent.change(saleBase, { target: { value: '0.1234567' } });
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  expect(
    await screen.findByText(
      '第 1 行售价：金额需为 0 到 1000000000 元之间（最多 6 位小数）'
    )
  ).toBeInTheDocument();
  expect(onSubmit).not.toHaveBeenCalled();

  fireEvent.change(saleBase, { target: { value: '1.6' } });
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  expect(onSubmit.mock.calls[0][0]).toEqual({
    alias_id: 'alias-1',
    currency: 'USD',
    tier_scheme: {
      levels: [
        { key: 'base', when: { context: '<=272000' } },
        { key: 'long', when: {} }
      ]
    },
    schedule_id: 'sched-1',
    items: [
      {
        item_code: 'text_input',
        per_units: 1000000,
        prices: { base: 1600000, long: 3000000 },
        cost_prices: { base: 800000, long: 1600000 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ]
  });
}, 60000);

it('价格弹窗往返保留 dimensions、多条件档位与关联时段规则', async () => {
  const record: ModelPriceSummary = {
    id: 'price-roundtrip',
    alias_id: 'alias-1',
    alias_name: 'qa-roundtrip',
    version_id: 'ver-1',
    version: 'v1',
    is_active_version: true,
    currency: 'USD',
    tier_scheme: {
      dimensions: {
        pixels: {
          mode: 'product',
          paths: ['response.width', 'response.height']
        }
      },
      levels: [
        {
          key: 'combo',
          when: { pixels: '<=1048576', resolution: '==1080P' }
        },
        { key: 'default', when: {} }
      ]
    },
    schedule_id: 'sched-roundtrip',
    schedule_name: '工作日规则',
    schedule: {
      rules: [
        {
          key: 'workdays',
          multiplier_bp: 12000,
          when: {
            days: ['mon', 'tue'],
            time: ['09:00-12:00', '14:00-18:00']
          }
        },
        { key: 'flat', multiplier_bp: 10000, when: {} }
      ],
      timezone: 'Asia/Shanghai'
    },
    items: [
      {
        id: 'item-roundtrip',
        item_code: 'text_input',
        per_units: 1000000,
        prices: { combo: 100, default: 200 },
        cost_prices: { combo: 0, default: 0 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ],
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  const onSubmit = vi.fn().mockResolvedValue(undefined);

  renderWithProviders(
    <PriceForm
      record={record}
      alias={alias}
      billingItems={[billingItem]}
      schedules={[]}
      submitting={false}
      onSubmit={onSubmit}
    />
  );

  expect(await screen.findByLabelText('档位键 1')).toHaveValue('combo');
  expect(screen.getByLabelText('默认档键')).toHaveValue('default');
  expect(screen.getByLabelText('档位条件值 1-1')).toHaveValue('1048576');
  expect(screen.getByLabelText('档位条件值 1-2')).toHaveValue('1080P');
  expect(screen.getByLabelText('售价 combo 1')).toHaveValue('0.0001');
  expect(screen.getByLabelText('售价 default 1')).toHaveValue('0.0002');
  expect(screen.getByRole('switch', { name: '启用时段规则' })).toBeChecked();
  expect(screen.getByTitle('工作日规则')).toBeInTheDocument();
  expect(screen.queryByLabelText('时段规则星期 1')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  const payload = onSubmit.mock.calls[0][0] as {
    tier_scheme: ModelPriceSummary['tier_scheme'];
    schedule_id: ModelPriceSummary['schedule_id'];
    items: unknown[];
  };
  expect(payload.tier_scheme).toEqual(record.tier_scheme);
  expect(payload.schedule_id).toBe('sched-roundtrip');
  expect(payload).not.toHaveProperty('schedule');
  expect(payload.items).toEqual([
    {
      item_code: 'text_input',
      per_units: 1000000,
      prices: { combo: 100, default: 200 },
      cost_prices: { combo: 0, default: 0 },
      cost_mode: 'computed',
      cost_mapping: {},
      status: 'active'
    }
  ]);
}, 60000);

it('档位编辑器区分条件档位与默认档并提交 tier_scheme 与各档价格键', async () => {
  const onSubmit = vi.fn().mockResolvedValue(undefined);
  renderWithProviders(
    <PriceForm
      record={null}
      alias={alias}
      billingItems={[billingItem]}
      schedules={[]}
      submitting={false}
      onSubmit={onSubmit}
    />
  );

  expect(
    await screen.findByText(
      '档位按从上到下匹配，命中第一个条件即用该档价格；未命中任何条件用默认档（无条件，放最后）'
    )
  ).toBeInTheDocument();
  expect(screen.getByText('默认档（无条件，最后匹配）')).toBeInTheDocument();
  expect(screen.getByLabelText('默认档键')).toHaveValue('default');
  expect(
    screen.getByText('无条件（未命中条件档位时使用；不可添加条件、不可删除）')
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /添加档位条件/ })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /删除档位/ })
  ).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('默认档键'), {
    target: { value: 'short-context' }
  });
  fireEvent.click(screen.getByRole('button', { name: '添加档位' }));
  const levelKeyInput = await screen.findByLabelText('档位键 1');
  fireEvent.change(levelKeyInput, {
    target: { value: 'long-context' }
  });
  expect(
    screen.getByRole('button', { name: '添加档位条件 1' })
  ).toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: '删除档位条件 1-1' })
  ).toBeDisabled();
  fireEvent.click(
    screen.getByRole('button', { name: '添加档位条件 1' })
  );
  expect(await screen.findByLabelText('档位条件值 1-2')).toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: '删除档位条件 1-1' })
  ).toBeEnabled();
  fireEvent.click(
    screen.getByRole('button', { name: '删除档位条件 1-2' })
  );
  await chooseOption('档位维度 1-1', 'context');
  await chooseOption('档位运算符 1-1', '>');
  fireEvent.change(screen.getByLabelText('档位条件值 1-1'), {
    target: { value: '272000' }
  });

  await chooseOption('计量项 1', 'text_input（文本输入）');
  fireEvent.change(screen.getByLabelText('售价 long-context 1'), {
    target: { value: '0.3' }
  });
  fireEvent.change(screen.getByLabelText('售价 short-context 1'), {
    target: { value: '0.1' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  const payload = onSubmit.mock.calls[0][0] as {
    tier_scheme: ModelPriceSummary['tier_scheme'];
    items: { prices: Record<string, number>; cost_prices: Record<string, number> }[];
  };
  expect(payload.tier_scheme).toEqual({
    levels: [
      { key: 'long-context', when: { context: '>272000' } },
      { key: 'short-context', when: {} }
    ]
  });
  expect(payload.items[0].prices).toEqual({
    'long-context': 300000,
    'short-context': 100000
  });
  expect(payload.items[0].cost_prices).toEqual({
    'long-context': 0,
    'short-context': 0
  });
}, 60000);

it('计费项页面支持新增校验、启停与删除', async () => {
  const postBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  const deleteUrls: string[] = [];
  let items = [billingItem];

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items,
          total: items.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/billing-items' && method === 'POST') {
        const body = JSON.parse(String(init?.body));
        postBodies.push(body);
        const created = {
          ...billingItem,
          id: 'bi-2',
          code: body.code,
          name: body.name,
          unit: body.unit,
          category: body.category
        };
        items = [...items, created];
        return jsonResponse(created, 201);
      }
      if (url.startsWith('/api/admin/v1/billing-items/') && method === 'PATCH') {
        const body = JSON.parse(String(init?.body));
        patchBodies.push({ url, body });
        items = items.map((item) =>
          url.endsWith(item.id) ? { ...item, ...body } : item
        );
        return jsonResponse(items.find((item) => url.endsWith(item.id)));
      }
      if (url.startsWith('/api/admin/v1/billing-items/') && method === 'DELETE') {
        deleteUrls.push(url);
        items = items.filter((item) => !url.endsWith(item.id));
        return new Response(null, { status: 204 });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(<BillingItemsTab />, adminUser);
  expect(await screen.findByText('text_input')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建计量项' }));
  await screen.findByRole('dialog');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(await screen.findByText('请输入计量项编码')).toBeInTheDocument();
  expect(await screen.findByText('请输入计量项名称')).toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('计量项编码'), {
    target: { value: 'video_cache_read' }
  });
  fireEvent.change(screen.getByLabelText('计量项名称'), {
    target: { value: '视频缓存读' }
  });
  await chooseOption('计量项单位', 'second');
  await chooseOption('计量项分类', 'cache（缓存）');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toMatchObject({
    code: 'video_cache_read',
    name: '视频缓存读',
    unit: 'second',
    category: 'cache'
  });

  const createdRow = (await screen.findByText('video_cache_read')).closest('tr');
  if (!createdRow) {
    throw new Error('billing row missing');
  }
  fireEvent.click(within(createdRow).getByRole('button', { name: '停用' }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    url: '/api/admin/v1/billing-items/bi-2',
    body: { status: 'disabled' }
  });

  const refreshedRow = (
    await screen.findByText('video_cache_read')
  ).closest('tr');
  if (!refreshedRow) {
    throw new Error('billing row missing after toggle');
  }
  fireEvent.click(within(refreshedRow).getByRole('button', { name: '删除' }));
  await confirmPopover('确认删除该计量项？');
  await waitFor(() =>
    expect(deleteUrls).toEqual(['/api/admin/v1/billing-items/bi-2'])
  );
}, 60000);

it('用量字段映射 Tab 支持说明、配置校验、新增与应用内置模板', async () => {
  const postBodies: unknown[] = [];
  const applyBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({ items: [alias], total: 1, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/usage-mappings/templates') {
        return jsonResponse({
          protocols: [
            {
              protocol_code: 'openai_chat',
              label: 'OpenAI Chat',
              items: [
                { item_code: 'text_input', config: 'usage.prompt_tokens' }
              ]
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/usage-mappings?')) {
        return jsonResponse({
          items: [
            {
              id: 'map-1',
              protocol_code: 'openai_chat',
              alias_id: null,
              alias_name: null,
              item_code: 'text_input',
              config: 'usage.prompt_tokens',
              status: 'active',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage-mappings' && method === 'POST') {
        postBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse(
          {
            id: 'map-2',
            protocol_code: 'openai_chat',
            alias_id: null,
            item_code: 'text_input',
            config: 'usage.generated_images',
            status: 'active',
            updated_at: '2026-12-25T01:00:00Z'
          },
          201
        );
      }
      if (
        url === '/api/admin/v1/usage-mappings/apply-template' &&
        method === 'POST'
      ) {
        applyBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse({ applied: 1 });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(<UsageMappingsTab />);
  expect(
    await screen.findByText('请选择协议或模型别名')
  ).toBeInTheDocument();
  expect(
    screen.getByText('什么是用量字段映射？')
  ).toBeInTheDocument();
  expect(
    screen.getByText(/未配置\/字段缺失的计费项按 0 处理并标记 mapping_miss/)
  ).toBeInTheDocument();

  expect(
    screen.getByRole('radio', { name: '协议模板' })
  ).toBeChecked();
  await chooseOption('映射作用域对象', 'OpenAI Chat');
  expect(await screen.findByText('usage.prompt_tokens')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新增字段映射' }));
  expect(
    await screen.findByText('新增用量字段映射')
  ).toBeInTheDocument();
  await chooseOption('映射计量项', 'text_input（文本输入）');
  fireEvent.change(screen.getByLabelText('映射配置'), {
    target: { value: '{invalid' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await screen.findByText('映射配置 JSON 格式不正确')
  ).toBeInTheDocument();
  expect(postBodies).toHaveLength(0);

  fireEvent.change(screen.getByLabelText('映射配置'), {
    target: { value: 'usage.generated_images' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    protocol_code: 'openai_chat',
    item_code: 'text_input',
    config: 'usage.generated_images',
    status: 'active'
  });
  expect(postBodies[0]).not.toHaveProperty('provider_id');

  await waitFor(() =>
    expect(
      screen.queryByText('新增用量字段映射')
    ).not.toBeInTheDocument()
  );
  fireEvent.click(screen.getByRole('button', { name: '应用内置模板' }));
  await screen.findByRole('dialog');
  await chooseOption('模板协议', 'OpenAI Chat（openai_chat，1 项）');
  fireEvent.click(screen.getByRole('button', { name: '应用模板' }));
  await waitFor(() => expect(applyBodies).toHaveLength(1));
  expect(applyBodies[0]).toEqual({
    protocol_code: 'openai_chat'
  });

  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  fireEvent.click(screen.getByRole('button', { name: '应用内置模板' }));
  let templateDialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(
      templateDialog.getByRole('radio', { name: '协议模板' })
    ).toBeChecked()
  );
  fireEvent.click(
    templateDialog.getByRole('radio', { name: '模型别名覆盖' })
  );
  expect(await templateDialog.findByText('目标模型别名')).toBeInTheDocument();
  fireEvent.click(templateDialog.getByRole('button', { name: /^取\s*消$/ }));
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(screen.getByRole('button', { name: '应用内置模板' }));
  templateDialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(
      templateDialog.getByRole('radio', { name: '协议模板' })
    ).toBeChecked()
  );
  expect(
    templateDialog.getByRole('radio', { name: '模型别名覆盖' })
  ).not.toBeChecked();
  expect(templateDialog.queryByText('目标模型别名')).not.toBeInTheDocument();

  fireEvent.click(
    templateDialog.getByRole('radio', { name: '模型别名覆盖' })
  );
  expect(await templateDialog.findByText('目标模型别名')).toBeInTheDocument();
  expect(templateDialog.getByText('选择模型别名')).toBeInTheDocument();
  await chooseOption('模板协议', 'OpenAI Chat（openai_chat，1 项）');
  await chooseOption('模板目标对象', 'gpt-4o');
  fireEvent.click(templateDialog.getByRole('button', { name: '应用模板' }));
  await waitFor(() => expect(applyBodies).toHaveLength(2));
  expect(applyBodies[1]).toEqual({
    protocol_code: 'openai_chat',
    alias_id: 'alias-1'
  });
  expect(applyBodies[1]).not.toHaveProperty('provider_id');
}, 60000);

it('汇率与计费 Tab 校验 fx 设置并保存，无节假日日历且普通管理员只读', async () => {
  const patchBodies: unknown[] = [];
  const fetchMock = vi.fn(
    async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse(settingsResponse);
      }
      if (url === '/api/admin/v1/settings' && method === 'PATCH') {
        patchBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse(settingsResponse);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    }
  );
  vi.stubGlobal('fetch', fetchMock);

  const first = renderWithProviders(<FxSettingsTab />, superAdmin);
  const defaultBp = await screen.findByLabelText('加价默认 bp');
  await waitFor(() => expect(defaultBp).toHaveValue('200'));
  expect(screen.getByLabelText('分币种覆盖币种 1')).toHaveValue('USD');
  expect(screen.getByLabelText('分币种覆盖 bp 1')).toHaveValue('300');
  expect(screen.getByLabelText('汇率源 URL')).toHaveValue(
    'https://fx.example.com/rates.json'
  );
  expect(screen.getByLabelText('汇率源 URL')).toHaveAttribute(
    'placeholder',
    'https://open.er-api.com/v6/latest/USD'
  );
  expect(
    screen.getByText(
      /默认 https:\/\/open\.er-api\.com\/v6\/latest\/USD.*留空表示未配置/
    )
  ).toBeInTheDocument();
  expect(screen.getByLabelText('手动汇率币种 1')).toHaveValue('USD');
  expect(screen.getByLabelText('手动汇率值 1')).toHaveValue('7.1');
  expect(screen.queryByText('节假日日历')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('节假日日期')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('节假日名称')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新增节假日' })
  ).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('刷新周期（秒）'), {
    target: { value: '30' }
  });
  fireEvent.click(screen.getByRole('button', { name: '保存汇率设置' }));
  expect(
    await screen.findByText('刷新周期需为不小于 60 的整数秒')
  ).toBeInTheDocument();
  expect(patchBodies).toHaveLength(0);

  fireEvent.change(screen.getByLabelText('刷新周期（秒）'), {
    target: { value: '300' }
  });
  fireEvent.change(defaultBp, { target: { value: '250' } });
  fireEvent.click(screen.getByRole('button', { name: '添加币种覆盖' }));
  fireEvent.change(screen.getByLabelText('分币种覆盖币种 2'), {
    target: { value: 'EUR' }
  });
  fireEvent.change(screen.getByLabelText('分币种覆盖 bp 2'), {
    target: { value: '250' }
  });
  fireEvent.click(screen.getByRole('button', { name: '保存汇率设置' }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    values: {
      fx_markup: {
        default_bp: 250,
        by_currency: { USD: 300, EUR: 250 }
      },
      fx_provider_url: 'https://fx.example.com/rates.json',
      fx_refresh_seconds: 300,
      fx_stale_seconds: 3600,
      fx_manual_rates: { USD: 7.1 }
    }
  });

  first.unmount();

  renderWithProviders(<FxSettingsTab />, adminUser);
  expect(await screen.findByLabelText('加价默认 bp')).toBeDisabled();
  expect(screen.getByLabelText('汇率源 URL')).toBeDisabled();
  expect(
    screen.queryByRole('button', { name: '保存汇率设置' })
  ).not.toBeInTheDocument();
  expect(screen.queryByText('节假日日历')).not.toBeInTheDocument();
}, 60000);

it('租户编辑表单可选择分组提交 group_id', async () => {
  const group: GroupSummary = {
    id: 'group-1',
    name: 'vip',
    multiplier_bp: 12000,
    description: '',
    status: 'active',
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  const tenant: TenantRecord = {
    id: 'tenant-1',
    name: 'Acme',
    slug: 'acme',
    status: 'active',
    contact_email: null,
    contact_phone: null,
    remark: '',
    balance: 0,
    group_id: null,
    group_name: null,
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  const onSubmit = vi.fn().mockResolvedValue(undefined);
  renderWithProviders(
    <TenantFormModal
      open
      record={tenant}
      groups={[group]}
      submitting={false}
      onCancel={() => undefined}
      onSubmit={onSubmit}
    />
  );

  await screen.findByRole('dialog');
  await chooseOption('租户分组', 'vip（1.2×）');
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  expect(onSubmit.mock.calls[0][0]).toMatchObject({
    name: 'Acme',
    slug: 'acme',
    group_id: 'group-1'
  });
}, 60000);
