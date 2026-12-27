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
import type { BillingSchedule } from '../api/billingSchedules';
import type { ModelAliasSummary } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AuthContext } from '../auth/AuthContext';
import { PriceConfigDrawer } from '../features/models/PriceConfigDrawer';
import { PriceForm } from '../features/models/PriceForm';
import { SettingsPage } from '../features/settings/SettingsPage';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-044' }
  });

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

const renderWithProviders = (
  ui: ReactNode,
  user: typeof adminUser | typeof superAdmin = superAdmin
) =>
  render(
    <AppProviders queryClient={createAppQueryClient()}>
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

const alias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '',
  status: 'active',
  target_count: 0,
  is_listed: false,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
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

const seedSchedule: BillingSchedule = {
  id: 'sched-seed',
  name: 'DeepSeek 分时（工作日高峰）',
  description: '',
  timezone: 'Asia/Shanghai',
  holiday_calendar: '',
  rules: [
    {
      key: 'peak-am',
      when: { days: 'mon-fri', time: ['09:00-12:00'] },
      multiplier_bp: 20000,
      applies_to: 'both'
    },
    {
      key: 'peak-pm',
      when: { days: 'mon-fri', time: ['14:00-18:00'] },
      multiplier_bp: 20000,
      applies_to: 'both'
    }
  ],
  used_by_count: 2,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T02:00:00Z'
};

const secondSchedule: BillingSchedule = {
  id: 'sched-2',
  name: '夜间折扣',
  description: '夜间',
  timezone: 'UTC',
  holiday_calendar: '',
  rules: [
    { key: 'night', when: { time: '22:00-06:00' }, multiplier_bp: 8000 },
    { key: 'base', when: {}, multiplier_bp: 10000 }
  ],
  used_by_count: 0,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T03:00:00Z'
};

it('系统设置含时段规则 Tab：列表、DeepSeek 预设新建、编辑与删除引用 409 提示', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const postBodies: unknown[] = [];
  const patchBodies: Record<string, unknown>[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (
        url === '/api/admin/v1/billing-schedules' &&
        method === 'GET'
      ) {
        return jsonResponse({ items: [seedSchedule, secondSchedule] });
      }
      if (url === '/api/admin/v1/billing-schedules' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        if (
          String(body.name).trim().toLowerCase() ===
          seedSchedule.name.toLowerCase()
        ) {
          return jsonResponse(
            {
              error: {
                code: 'schedule_name_exists',
                message: '时段规则名称已存在',
                request_id: 'req-044-dup'
              }
            },
            409
          );
        }
        return jsonResponse(
          { ...seedSchedule, ...body, id: 'sched-created' },
          201
        );
      }
      if (
        url === '/api/admin/v1/billing-schedules/sched-seed' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        return jsonResponse({ ...seedSchedule, ...body });
      }
      if (
        url === '/api/admin/v1/billing-schedules/sched-seed' &&
        method === 'DELETE'
      ) {
        return jsonResponse(
          {
            error: {
              code: 'schedule_in_use',
              message: '时段规则正被 2 个模型价格使用，无法删除',
              request_id: 'req-044-in-use'
            }
          },
          409
        );
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(<SettingsPage />);
  expect(
    await screen.findByRole('heading', { name: '系统设置' })
  ).toBeInTheDocument();
  const tabs = await screen.findAllByRole('tab');
  expect(tabs.map((tab) => tab.textContent)).toEqual([
    '基础设置',
    '供应商',
    '汇率与计费',
    '时段规则',
    '配置版本'
  ]);

  fireEvent.click(screen.getByRole('tab', { name: '时段规则' }));
  expect(
    await screen.findByText('DeepSeek 分时（工作日高峰）')
  ).toBeInTheDocument();
  const seedRow = screen
    .getByText('DeepSeek 分时（工作日高峰）')
    .closest('tr');
  if (!seedRow) {
    throw new Error('schedule row missing');
  }
  expect(within(seedRow).getByText('Asia/Shanghai')).toBeInTheDocument();
  expect(within(seedRow).getByText('2 条规则')).toBeInTheDocument();
  expect(
    within(seedRow).getByText('peak-am ×2 / peak-pm ×2')
  ).toBeInTheDocument();
  expect(within(seedRow).getByText('2')).toBeInTheDocument();
  expect(within(seedRow).getByText('2026-12-25 10:00:00')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建时段规则' }));
  let dialog = within(await screen.findByRole('dialog'));
  const nameInput = dialog.getByLabelText('时段规则名称');
  expect(nameInput).toHaveValue('');
  expect(dialog.getByLabelText('时段规则时区')).toHaveValue('Asia/Shanghai');
  expect(
    dialog.queryByLabelText('时段规则节假日日历')
  ).not.toBeInTheDocument();
  expect(
    dialog.getByText(
      '高峰 2 倍，其余时段按基础价（空闲价）1×；节假日暂不单独处理'
    )
  ).toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: 'DeepSeek 分时预设' }));
  expect(nameInput).toHaveValue('');
  expect(
    dialog.getByText('已填充预设规则，请填写规则名称')
  ).toBeInTheDocument();
  expect(dialog.getByLabelText('时段规则键 1')).toHaveValue('peak-am');
  expect(dialog.getByLabelText('时段规则星期 1')).toHaveValue('mon-fri');
  expect(dialog.getByLabelText('时段规则时间 1')).toHaveValue('09:00-12:00');
  expect(dialog.getByLabelText('时段规则倍率 1')).toHaveValue('2');
  expect(dialog.getByLabelText('时段规则键 2')).toHaveValue('peak-pm');
  expect(dialog.getByLabelText('时段规则倍率 2')).toHaveValue('2');
  expect(dialog.queryByLabelText('时段规则键 3')).not.toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await dialog.findByText('请输入时段规则名称')
  ).toBeInTheDocument();
  expect(postBodies).toHaveLength(0);

  fireEvent.change(nameInput, { target: { value: 'QA 分时（工作日高峰）' } });
  expect(
    dialog.queryByText('已填充预设规则，请填写规则名称')
  ).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    name: 'QA 分时（工作日高峰）',
    description: '',
    timezone: 'Asia/Shanghai',
    holiday_calendar: '',
    rules: [
      {
        key: 'peak-am',
        when: { days: 'mon-fri', time: ['09:00-12:00'] },
        multiplier_bp: 20000,
        applies_to: 'both'
      },
      {
        key: 'peak-pm',
        when: { days: 'mon-fri', time: ['14:00-18:00'] },
        multiplier_bp: 20000,
        applies_to: 'both'
      }
    ]
  });
  expect(await screen.findByText('时段规则已创建')).toBeInTheDocument();
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(screen.getByRole('button', { name: '新建时段规则' }));
  dialog = within(await screen.findByRole('dialog'));
  fireEvent.change(dialog.getByLabelText('时段规则名称'), {
    target: { value: 'DeepSeek 分时（工作日高峰）' }
  });
  fireEvent.click(dialog.getByRole('button', { name: 'DeepSeek 分时预设' }));
  expect(dialog.getByLabelText('时段规则名称')).toHaveValue(
    'DeepSeek 分时（工作日高峰）'
  );
  expect(
    dialog.queryByText('已填充预设规则，请填写规则名称')
  ).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(2));
  expect(
    await screen.findByText('时段规则名称已存在')
  ).toBeInTheDocument();
  expect(screen.getByRole('dialog')).toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^取\s*消$/ }));
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const refreshedSeedRow = (
    await screen.findByText('DeepSeek 分时（工作日高峰）')
  ).closest('tr');
  if (!refreshedSeedRow) {
    throw new Error('schedule row missing after create');
  }
  fireEvent.click(within(refreshedSeedRow).getByRole('button', { name: '编辑' }));
  dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByLabelText('时段规则倍率 1')).toHaveValue('2');
  expect(dialog.getByLabelText('时段规则倍率 2')).toHaveValue('2');
  fireEvent.change(dialog.getByLabelText('时段规则名称'), {
    target: { value: 'DeepSeek 分时（改）' }
  });
  fireEvent.change(dialog.getByLabelText('时段规则倍率 2'), {
    target: { value: '0.5' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toMatchObject({
    name: 'DeepSeek 分时（改）',
    timezone: 'Asia/Shanghai',
    holiday_calendar: '',
    rules: [
      {
        key: 'peak-am',
        when: { days: 'mon-fri', time: ['09:00-12:00'] },
        multiplier_bp: 20000,
        applies_to: 'both'
      },
      {
        key: 'peak-pm',
        when: { days: 'mon-fri', time: ['14:00-18:00'] },
        multiplier_bp: 5000,
        applies_to: 'both'
      }
    ]
  });
  const savedRules = patchBodies[0].rules;
  expect(Array.isArray(savedRules)).toBe(true);
  if (Array.isArray(savedRules)) {
    expect(savedRules).toHaveLength(2);
    for (const rule of savedRules) {
      if (rule && typeof rule === 'object' && 'when' in rule) {
        expect(rule.when).not.toHaveProperty('holiday');
      }
    }
  }
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const deleteRow = (
    await screen.findByText('DeepSeek 分时（工作日高峰）')
  ).closest('tr');
  if (!deleteRow) {
    throw new Error('schedule row missing before delete');
  }
  fireEvent.click(within(deleteRow).getByRole('button', { name: '删除' }));
  await confirmPopover('确认删除时段规则「DeepSeek 分时（工作日高峰）」？');
  expect(
    await screen.findByText('时段规则使用中，无法删除')
  ).toBeInTheDocument();
  expect(
    screen.getByText(
      '该时段规则正被 2 个模型价格使用，请先在模型价格中停用该规则'
    )
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('时段规则 Tab 普通管理员只读：无新建/编辑/删除按钮', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [seedSchedule] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  renderWithProviders(<SettingsPage />, adminUser);
  fireEvent.click(await screen.findByRole('tab', { name: '时段规则' }));
  expect(
    await screen.findByText('DeepSeek 分时（工作日高峰）')
  ).toBeInTheDocument();
  expect(
    screen.getByText('仅超级管理员可维护时段规则')
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建时段规则' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '编辑' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '删除' })
  ).not.toBeInTheDocument();
}, 60000);

it('价格表单启用时段规则开关/下拉校验与提交 schedule_id', async () => {
  const onSubmit = vi.fn().mockResolvedValue(undefined);
  renderWithProviders(
    <PriceForm
      record={null}
      alias={alias}
      billingItems={[billingItem]}
      schedules={[seedSchedule, secondSchedule]}
      submitting={false}
      onSubmit={onSubmit}
    />
  );

  const scheduleSwitch = await screen.findByRole('switch', {
    name: '启用时段规则'
  });
  expect(scheduleSwitch).not.toBeChecked();
  expect(
    screen.queryByRole('combobox', { name: '时段规则' })
  ).not.toBeInTheDocument();
  expect(
    screen.getByText('时段规则在 系统设置 → 时段规则 维护')
  ).toBeInTheDocument();
  expect(screen.getByTitle('人民币（CNY）')).toBeInTheDocument();

  await chooseOption('计量项 1', 'text_input（文本输入）');
  fireEvent.click(scheduleSwitch);
  expect(
    screen.getByRole('combobox', { name: '时段规则' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(await screen.findByText('请选择时段规则')).toBeInTheDocument();
  expect(onSubmit).not.toHaveBeenCalled();

  await chooseOption('时段规则', '夜间折扣');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  const payload = onSubmit.mock.calls[0][0] as Record<string, unknown>;
  expect(payload.schedule_id).toBe('sched-2');
  expect(payload.currency).toBe('CNY');
  expect(payload).not.toHaveProperty('schedule');
}, 60000);

it('价格表单编辑回显 schedule_id，关闭开关提交 null', async () => {
  const onSubmit = vi.fn().mockResolvedValue(undefined);
  const record: ModelPriceSummary = {
    id: 'price-1',
    alias_id: 'alias-1',
    alias_name: 'gpt-4o',
    version_id: 'ver-1',
    version: 'v1',
    is_active_version: true,
    currency: 'USD',
    tier_scheme: { levels: [] },
    schedule_id: 'sched-seed',
    schedule_name: 'DeepSeek 分时（工作日高峰）',
    schedule: {
      timezone: 'Asia/Shanghai',
      holiday_calendar: '',
      rules: seedSchedule.rules
    },
    items: [
      {
        id: 'item-1',
        item_code: 'text_input',
        per_units: 1000000,
        prices: { default: 1000000 },
        cost_prices: { default: 0 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ],
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  renderWithProviders(
    <PriceForm
      record={record}
      alias={alias}
      billingItems={[billingItem]}
      schedules={[seedSchedule, secondSchedule]}
      submitting={false}
      onSubmit={onSubmit}
    />
  );

  const scheduleSwitch = await screen.findByRole('switch', {
    name: '启用时段规则'
  });
  expect(scheduleSwitch).toBeChecked();
  expect(
    screen.getByTitle('DeepSeek 分时（工作日高峰）')
  ).toBeInTheDocument();
  expect(
    screen.getByRole('combobox', { name: '时段规则' })
  ).toBeInTheDocument();

  fireEvent.click(scheduleSwitch);
  expect(
    screen.queryByRole('combobox', { name: '时段规则' })
  ).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  const payload = onSubmit.mock.calls[0][0] as Record<string, unknown>;
  expect(payload.schedule_id).toBeNull();
  expect(payload).not.toHaveProperty('schedule');
}, 60000);

it('价格配置抽屉回显时段规则名称，未关联时不启用', async () => {
  const withSchedule: ModelPriceSummary = {
    id: 'price-1',
    alias_id: 'alias-1',
    alias_name: 'gpt-4o',
    version_id: 'ver-1',
    version: 'v1',
    is_active_version: true,
    currency: 'USD',
    tier_scheme: { levels: [] },
    schedule_id: 'sched-seed',
    schedule_name: 'DeepSeek 分时（工作日高峰）',
    schedule: {},
    items: [
      {
        id: 'item-1',
        item_code: 'text_input',
        per_units: 1000000,
        prices: { default: 1000000 },
        cost_prices: { default: 0 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ],
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  const withoutSchedule: ModelPriceSummary = {
    ...withSchedule,
    schedule_id: null,
    schedule_name: null
  };
  let currentPrices = [withSchedule];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/models/alias-1/versions') {
        return jsonResponse({
          items: [
            {
              id: 'ver-1',
              alias_id: 'alias-1',
              version: 'v1',
              description: '',
              status: 'active',
              activated_at: '2026-12-25T01:00:00Z',
              route_count: 0,
              price_summary: { has_price: true, currency: 'USD', item_count: 1 },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/models/prices?')) {
        return jsonResponse({
          items: currentPrices,
          total: currentPrices.length,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [seedSchedule] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  const first = renderWithProviders(
    <PriceConfigDrawer alias={alias} onClose={() => undefined} />
  );
  expect(await screen.findByText('价格配置 · gpt-4o')).toBeInTheDocument();
  expect(
    await screen.findByTitle('DeepSeek 分时（工作日高峰）')
  ).toBeInTheDocument();
  expect(
    screen.getByRole('switch', { name: '启用时段规则' })
  ).toBeChecked();
  expect(screen.getByTitle('美元（USD）')).toBeInTheDocument();
  first.unmount();

  currentPrices = [withoutSchedule];
  renderWithProviders(
    <PriceConfigDrawer alias={alias} onClose={() => undefined} />
  );
  expect(await screen.findByText('价格配置 · gpt-4o')).toBeInTheDocument();
  await waitFor(() =>
    expect(
      screen.queryByRole('combobox', { name: '时段规则' })
    ).not.toBeInTheDocument()
  );
  expect(
    screen.getByRole('switch', { name: '启用时段规则' })
  ).not.toBeChecked();
}, 60000);

it('配置版本筛选包含 billing_schedules 并按该表过滤', async () => {
  const revisionUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/admin/v1/config/revisions/latest') {
        return jsonResponse({
          revision: 3,
          table_name: 'billing_schedules',
          op: 'insert',
          summary: 'billing_schedules created',
          created_at: '2026-12-26T08:00:00Z'
        });
      }
      if (url.startsWith('/api/admin/v1/config/revisions?')) {
        revisionUrls.push(url);
        return jsonResponse({
          items: [],
          total: 0,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  renderWithProviders(<SettingsPage />);
  await screen.findByRole('heading', { name: '系统设置' });
  fireEvent.click(screen.getByRole('tab', { name: '配置版本' }));
  fireEvent.mouseDown(screen.getByRole('combobox', { name: '筛选配置表' }));
  const dropdown = await waitFor(() => {
    const element = document.querySelector(
      '.ant-select-dropdown:not(.ant-select-dropdown-hidden)'
    );
    if (!element) {
      throw new Error('config table dropdown missing');
    }
    return element as HTMLElement;
  });
  const holder = dropdown.querySelector('.rc-virtual-list-holder');
  if (!(holder instanceof HTMLElement)) {
    throw new Error('config table dropdown holder missing');
  }
  fireEvent.scroll(holder, { target: { scrollTop: 9999 } });
  const option = await screen.findByTitle('billing_schedules');
  fireEvent.click(option);
  await waitFor(() =>
    expect(
      revisionUrls.some(
        (url) => url ===
          '/api/admin/v1/config/revisions?page=1&page_size=20&table_name=billing_schedules'
      )
    ).toBe(true)
  );
}, 60000);
