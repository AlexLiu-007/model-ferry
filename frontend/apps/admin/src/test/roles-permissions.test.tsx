import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type {
  UsageRequestDetail,
  UsageRequestItem
} from '../api/usage';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'roles-test' }
  });

const renderAdmin = (initialEntry: string) =>
  render(
    <MemoryRouter
      initialEntries={[initialEntry]}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  );

const operationsUser = {
  id: 'op-1',
  username: 'ops',
  email: 'ops@example.com',
  display_name: '运营',
  role: 'operations',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const financeUser = {
  id: 'fin-1',
  username: 'finance',
  email: 'finance@example.com',
  display_name: '财务',
  role: 'finance',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const alias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-6-2-sol',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '',
  status: 'active',
  target_count: 1,
  is_listed: true,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: true,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'high'],
  entry_protocols: ['openai_chat', 'openai_responses'],
  discount_bp: 10000,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-1',
  name: 'deepseek',
  base_url: 'https://api.deepseek.com/v1',
  protocol_base_urls: {},
  weight: 1,
  cost_discount_bp: 10000,
  status: 'active',
  remark: '',
  key_count: 1,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const tenantUser = {
  id: 'user-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  email: 'u@acme.test',
  display_name: 'User',
  role: 'owner' as const,
  registered_via: 'portal_signup' as const,
  status: 'active' as const,
  disabled_reason: null,
  registered_at: '2026-12-25T01:00:00Z',
  last_login_at: null,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const tenantTree = {
  items: [
    {
      id: 'tenant-1',
      name: 'Acme',
      slug: 'acme',
      status: 'active',
      contact_email: 'owner@acme.test',
      contact_phone: null,
      remark: '',
      balance: 1_000_000,
      created_at: '2026-12-25T01:00:00Z',
      updated_at: '2026-12-25T01:00:00Z',
      users: [tenantUser]
    }
  ],
  total: 1,
  page: 1,
  page_size: 20
};

const requestItem: UsageRequestItem = {
  request_id: 'req-op',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  key_id: 'key-1',
  key_prefix: 'sk-mf-Op',
  key_name: 'ops-key',
  user_id: 'user-1',
  model: 'gpt-6-2-sol',
  channel_id: 'channel-1',
  channel_name: 'deepseek',
  status: 'success',
  error_class: null,
  http_status: 200,
  prompt_tokens: 100,
  completion_tokens: 50,
  cached_input_tokens: 10,
  cache_write_tokens: 5,
  reasoning_tokens: 0,
  total_tokens: 150,
  cost_micro: 2_500_000,
  upstream_cost_micro: 1_500_000,
  currency: 'CNY',
  estimated: false,
  ttft_ms: 120,
  duration_ms: 800,
  attempt_count: 1,
  error_message: '',
  created_at: '2026-12-27T01:00:00Z'
};

const detail: UsageRequestDetail = {
  ...requestItem,
  price_snapshot: { revision: 1 },
  raw_usage: { prompt_tokens: 100 },
  trace_id: 'trace-op',
  upstream_model: 'gpt-6-2-sol-upstream',
  provider_id: 'provider-1',
  provider_code: 'openai',
  upstream_request_id: 'up-op',
  upstream_ttft_ms: 90,
  queue_ms: 5,
  gateway_node: 'gw-1',
  inflight_at_start: 1,
  perf: { attempts: 1 },
  dropped_fields: [],
  config_revision: 1,
  pricing_currency: 'CNY',
  fx_market_rate: 1,
  fx_effective_rate: 1,
  fx_markup_bp: 0,
  fx_source: '',
  fx_fetched_at: null,
  entry_protocol: 'openai_chat',
  protocol: 'openai_chat',
  client_ip: '127.0.0.1',
  user_agent: 'test-agent',
  model_version: 'v1',
  version_id: 'ver-1',
  attempts: [
    {
      attempt_index: 1,
      channel_id: 'channel-1',
      channel_name: 'deepseek',
      upstream_model: 'gpt-6-2-sol-upstream',
      status: 'success',
      error_class: null,
      http_status: 200,
      prompt_tokens: 100,
      completion_tokens: 50,
      cached_input_tokens: 10,
      cache_write_tokens: 5,
      reasoning_tokens: 0,
      total_tokens: 150,
      cost_micro: 2_500_000,
      upstream_cost_micro: 1_500_000,
      ttft_ms: 120,
      upstream_ttft_ms: 90,
      queue_ms: 5,
      duration_ms: 800,
      error_message: '',
      raw_usage: {},
      perf: {},
      created_at: '2026-12-27T01:00:00Z'
    }
  ],
  items: [
    {
      item_code: 'request',
      alias_name: 'gpt-6-2-sol',
      upstream_model: 'gpt-6-2-sol-upstream',
      model_version: 'v1',
      entry_protocol: 'openai_chat',
      protocol: 'openai_chat',
      provider_id: 'provider-1',
      provider_code: 'openai',
      provider_name: 'OpenAI',
      channel_id: 'channel-1',
      channel_name: 'deepseek',
      trace_id: 'trace-op',
      upstream_request_id: 'up-op',
      error_class: null,
      http_status: 200,
      upstream_error: {},
      requested_at: '2026-12-27T01:00:00Z',
      completed_at: '2026-12-27T01:00:01Z',
      stream: true,
      attempt_count: 1,
      queue_ms: 5,
      ttft_ms: 120,
      upstream_ttft_ms: 90,
      duration_ms: 800,
      upstream_duration_ms: 750,
      output_tps: 50,
      gateway_node: 'gw-1',
      inflight_at_start: 1,
      perf: {},
      quantity_micro: 1_000_000,
      unit: 'request',
      level_key: 'default',
      unit_price_micro: 2_500_000,
      per_units: 1,
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      channel_discount_bp: 10000,
      sale_discount_source: 'none',
      pricing_currency: 'CNY',
      amount_pricing_micro: 2_500_000,
      fx_rate_id: null,
      fx_market_rate: 1,
      fx_effective_rate: 1,
      fx_markup_bp: 0,
      fx_source: '',
      fx_fetched_at: null,
      amount_market_cny_micro: 2_500_000,
      amount_cny_micro: 2_500_000,
      fx_cost_cny_micro: 0,
      cost_amount_pricing_micro: 1_500_000,
      cost_fx_rate: 1,
      cost_amount_cny_micro: 1_500_000,
      mapping_miss: false,
      snapshot: {},
      created_at: '2026-12-27T01:00:01Z'
    }
  ]
};

const emptyOverview = {
  requests: 3,
  success_count: 3,
  error_count: 0,
  canceled_count: 0,
  success_rate: 1,
  prompt_tokens: 300,
  completion_tokens: 150,
  cache_write_tokens: 15,
  cached_input_tokens: 30,
  total_tokens: 450,
  cost_micro: 7_500_000,
  upstream_cost_micro: 4_500_000,
  profit_micro: 3_000_000,
  avg_ttft_ms: 120,
  avg_duration_ms: 800,
  days: [],
  channels: [
    {
      channel_id: 'channel-1',
      channel_name: 'deepseek',
      requests: 3,
      success_count: 3,
      error_count: 0,
      avg_ttft_ms: 120,
      avg_duration_ms: 800,
      total_tokens: 450,
      cost_micro: 7_500_000,
      upstream_cost_micro: 4_500_000,
      profit_micro: 3_000_000
    }
  ]
};

it('运营角色仅展示运营菜单、隐藏财务数据与财务操作', async () => {
  const requestedUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      requestedUrls.push(`${init?.method ?? 'GET'} ${url}`);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(operationsUser);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/usage/overview')) {
        return jsonResponse(emptyOverview);
      }
      if (url.startsWith('/api/admin/v1/usage/requests/req-op')) {
        return jsonResponse(detail);
      }
      if (url.startsWith('/api/admin/v1/usage/requests?')) {
        return jsonResponse({ items: [requestItem], total: 1, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({ items: [alias], total: 1, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/tenants/tree?')) {
        return jsonResponse(tenantTree);
      }
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({ items: [channel], total: 1, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/tenant-rate-limits?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'op-token');

  const dashboard = renderAdmin('/');
  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  for (const title of ['租户', '财务与账单', '渠道与模型', '定价与限流', '用量计费', '系统']) {
    const groupTitle = within(sidebar)
      .queryByText(title)
      ?.closest<HTMLElement>('.ant-menu-submenu-title');
    if (groupTitle && groupTitle.getAttribute('aria-expanded') === 'false') {
      fireEvent.click(groupTitle);
    }
  }
  for (const label of ['仪表盘', '租户管理', '渠道管理', '模型管理', '模型路由', '用量日志', '租户限流']) {
    expect(within(sidebar).getByRole('menuitem', { name: new RegExp(label) })).toBeInTheDocument();
  }
  for (const label of ['钱包', '充值审核', '账单报表', '租户折扣', '汇率设置', '时段规则', '计费项', '审计日志', '系统设置', '管理员账号']) {
    expect(within(sidebar).queryByRole('menuitem', { name: new RegExp(label) })).not.toBeInTheDocument();
  }
  expect(
    within(sidebar).getByRole('menuitem', { name: /供应商/ })
  ).toBeInTheDocument();
  expect(within(sidebar).getByText('定价与限流')).toBeInTheDocument();
  expect(screen.queryByText('利润分析')).not.toBeInTheDocument();
  expect(screen.queryByText('渠道利润贡献')).not.toBeInTheDocument();
  expect(screen.queryByText('上游成本')).not.toBeInTheDocument();
  expect(screen.queryByText('毛利')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '充值审核' })
  ).not.toBeInTheDocument();
  expect(
    requestedUrls.some((entry) => entry.includes('/audit-logs'))
  ).toBe(false);
  dashboard.unmount();

  const usage = renderAdmin('/usage-logs');
  expect(
    await screen.findByText('gpt-6-2-sol')
  ).toBeInTheDocument();
  expect(screen.queryByRole('columnheader', { name: '成本' })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '详情' }));
  expect(await screen.findByText('调用详情')).toBeInTheDocument();
  const drawer = document.querySelector<HTMLElement>('.ant-drawer-content');
  expect(drawer).not.toBeNull();
  await waitFor(() =>
    expect(within(drawer as HTMLElement).getByText('Token 与用量')).toBeInTheDocument()
  );
  for (const text of ['实际费用', '上游成本', '扣费明细', '价格快照']) {
    expect(within(drawer as HTMLElement).queryByText(text)).not.toBeInTheDocument();
  }
  usage.unmount();

  const models = renderAdmin('/models');
  expect(
    await screen.findByRole('heading', { name: '模型管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('gpt-6-2-sol')).toBeInTheDocument();
  expect(screen.queryAllByRole('tab')).toHaveLength(0);
  expect(
    screen.queryByRole('button', { name: /设置模型折扣/ })
  ).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: '新建模型别名' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '版本管理' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '编辑' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '删除' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '价格配置' })).not.toBeInTheDocument();
  models.unmount();

  const channels = renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('deepseek')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '新建渠道' })).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '编辑' }));
  const channelDialog = within(await screen.findByRole('dialog'));
  expect(channelDialog.queryByLabelText('渠道成本折扣')).not.toBeInTheDocument();
  channels.unmount();

  const tenants = renderAdmin('/tenants');
  expect(
    await screen.findByRole('heading', { name: '租户管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(screen.queryByRole('columnheader', { name: '余额（元）' })).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'API Key' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '编辑' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
  expect(
    screen.getByRole('switch', { name: '切换 u@acme.test 状态' })
  ).toBeInTheDocument();
  tenants.unmount();

  const rateLimits = renderAdmin('/tenant-rate-limits');
  expect(
    await screen.findByRole('heading', { name: '租户限流' })
  ).toBeInTheDocument();
  expect(
    await screen.findByRole('button', { name: '新建租户限流' })
  ).toBeInTheDocument();
  rateLimits.unmount();

  renderAdmin('/wallets');
  expect(
    await screen.findByText('当前角色无权访问该页面')
  ).toBeInTheDocument();
  expect(
    requestedUrls.some((entry) => entry.includes('/wallets'))
  ).toBe(false);
}, 60000);

it('财务角色可维护价格/成本/汇率/时段，但不能访问运维与系统设置页面', async () => {
  const patchBodies: Array<{ url: string; body: unknown }> = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(financeUser);
      }
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse({
          items: [
            {
              key: 'fx_markup',
              value: { default_bp: 200, by_currency: {} },
              type: 'json',
              description: '',
              default_value: { default_bp: 200, by_currency: {} },
              updated_by: null,
              updated_at: null
            },
            {
              key: 'fx_provider_url',
              value: '',
              type: 'string',
              description: '',
              default_value: 'https://open.er-api.com/v6/latest/USD',
              updated_by: null,
              updated_at: null
            },
            {
              key: 'fx_refresh_seconds',
              value: 600,
              type: 'int',
              description: '',
              default_value: 600,
              updated_by: null,
              updated_at: null
            },
            {
              key: 'fx_stale_seconds',
              value: 3600,
              type: 'int',
              description: '',
              default_value: 3600,
              updated_by: null,
              updated_at: null
            },
            {
              key: 'fx_manual_rates',
              value: {},
              type: 'json',
              description: '',
              default_value: {},
              updated_by: null,
              updated_at: null
            }
          ]
        });
      }
      if (url === '/api/admin/v1/fx/settings' && method === 'PATCH') {
        patchBodies.push({ url, body: JSON.parse(String(init?.body)) });
        return jsonResponse({ items: [] });
      }
      if (url === '/api/admin/v1/models/alias-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push({ url, body });
        return jsonResponse({ ...alias, ...body });
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({ items: [alias], total: 1, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({ items: [channel], total: 1, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [
            {
              id: 'provider-1',
              code: 'openai',
              name: 'OpenAI',
              status: 'active',
              remark: '',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (
        url === '/api/admin/v1/channels/channel-1/cost-discount' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push({ url, body });
        return jsonResponse({ ...channel, cost_discount_bp: body.cost_discount_bp });
      }
      if (url.startsWith('/api/admin/v1/tenants/tree?')) {
        return jsonResponse(tenantTree);
      }
      if (url.startsWith('/api/admin/v1/billing-schedules')) {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/tenant-discounts?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/tenant-rate-limits?')) {
        return jsonResponse({
          items: [
            {
              id: 'rate-1',
              tenant_id: 'tenant-1',
              tenant_name: 'Acme',
              alias_id: null,
              model_name: null,
              rpm_limit: 100,
              tpm_limit: null,
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'finance-token');

  const models = renderAdmin('/models');
  expect(
    await screen.findByRole('heading', { name: '模型管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('gpt-6-2-sol')).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  for (const title of ['租户', '财务与账单', '渠道与模型', '定价与限流', '用量计费', '系统']) {
    const groupTitle = within(sidebar)
      .queryByText(title)
      ?.closest<HTMLElement>('.ant-menu-submenu-title');
    if (groupTitle && groupTitle.getAttribute('aria-expanded') === 'false') {
      fireEvent.click(groupTitle);
    }
  }
  for (const label of ['租户管理', '充值审核', '钱包', '账单报表', '租户折扣', '汇率设置', '时段规则', '租户限流', '供应商', '渠道管理', '模型管理', '用量日志', '计费项', '审计日志']) {
    expect(within(sidebar).getByRole('menuitem', { name: new RegExp(label) })).toBeInTheDocument();
  }
  for (const label of ['模型路由', '管理员账号', '系统设置']) {
    expect(within(sidebar).queryByRole('menuitem', { name: new RegExp(label) })).not.toBeInTheDocument();
  }
  expect(screen.queryAllByRole('tab')).toHaveLength(0);
  expect(screen.getByRole('button', { name: '价格配置' })).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '新建模型别名' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '版本管理' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
  fireEvent.click(
    await screen.findByRole('button', {
      name: '设置模型折扣 gpt-6-2-sol'
    })
  );
  const discountDialog = within(await screen.findByRole('dialog'));
  expect(
    await screen.findByText('设置模型折扣 · gpt-6-2-sol')
  ).toBeInTheDocument();
  fireEvent.change(discountDialog.getByLabelText('模型默认折扣'), {
    target: { value: '0.85' }
  });
  fireEvent.click(discountDialog.getByRole('button', { name: /保\s*存/ }));
  await waitFor(() =>
    expect(
      patchBodies.some((entry) => entry.url === '/api/admin/v1/models/alias-1')
    ).toBe(true)
  );
  expect(
    patchBodies.find((entry) => entry.url === '/api/admin/v1/models/alias-1')
      ?.body
  ).toEqual({ discount_bp: 8500 });
  models.unmount();

  const channels = renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('deepseek')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '新建渠道' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '密钥池' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '认证配置' })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '设置成本折扣' }));
  const costDialog = within(await screen.findByRole('dialog'));
  fireEvent.change(costDialog.getByLabelText('渠道成本折扣'), {
    target: { value: '0.6' }
  });
  fireEvent.click(costDialog.getByRole('button', { name: /保\s*存/ }));
  await waitFor(() =>
    expect(patchBodies.some((entry) => entry.url.endsWith('/cost-discount'))).toBe(true)
  );
  expect(
    patchBodies.find((entry) => entry.url.endsWith('/cost-discount'))?.body
  ).toEqual({ cost_discount_bp: 6000 });
  channels.unmount();

  const tenants = renderAdmin('/tenants');
  expect(
    await screen.findByRole('heading', { name: '租户管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(screen.getByRole('columnheader', { name: '余额（元）' })).toBeInTheDocument();
  expect(screen.queryByRole('columnheader', { name: '操作' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'API Key' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
  expect(screen.queryByRole('switch')).not.toBeInTheDocument();
  tenants.unmount();

  const fx = renderAdmin('/fx-settings');
  expect(
    await screen.findByRole('heading', { name: '汇率设置' })
  ).toBeInTheDocument();
  const saveFx = await screen.findByRole('button', { name: '保存汇率设置' });
  fireEvent.click(saveFx);
  await waitFor(() =>
    expect(patchBodies.some((entry) => entry.url.endsWith('/fx/settings'))).toBe(true)
  );
  const fxBody = patchBodies.find((entry) =>
    entry.url.endsWith('/fx/settings')
  )?.body as { values: Record<string, unknown> };
  expect(fxBody.values.fx_markup).toEqual({
    default_bp: 200,
    by_currency: {}
  });
  fx.unmount();

  const schedules = renderAdmin('/billing-schedules');
  expect(
    await screen.findByRole('heading', { name: '时段规则' })
  ).toBeInTheDocument();
  expect(
    await screen.findByRole('button', { name: '新建时段规则' })
  ).toBeInTheDocument();
  schedules.unmount();

  const discounts = renderAdmin('/tenant-discounts');
  expect(
    await screen.findByRole('heading', { name: '租户折扣' })
  ).toBeInTheDocument();
  expect(
    await screen.findByRole('button', { name: '新建租户折扣' })
  ).toBeInTheDocument();
  discounts.unmount();

  const rateLimits = renderAdmin('/tenant-rate-limits');
  expect(
    await screen.findByRole('heading', { name: '租户限流' })
  ).toBeInTheDocument();
  expect(await screen.findByText('全部模型（租户级）')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建租户限流' })
  ).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
  rateLimits.unmount();

  const providers = renderAdmin('/providers');
  expect(
    await screen.findByRole('heading', { name: '供应商' })
  ).toBeInTheDocument();
  expect(await screen.findByText('OpenAI')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '新建供应商' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
  providers.unmount();

  const routeTargets = renderAdmin('/route-targets');
  expect(
    await screen.findByText('当前角色无权访问该页面')
  ).toBeInTheDocument();
  routeTargets.unmount();

  renderAdmin('/settings');
  expect(
    await screen.findByText('当前角色无权访问该页面')
  ).toBeInTheDocument();
}, 120000);
