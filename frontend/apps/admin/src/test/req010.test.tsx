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
import type { GroupSummary } from '../api/groups';
import type { ModelAliasSummary } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import type { RouteTargetSummary } from '../api/route-targets';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-010' }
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

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const defaultCapabilities: Pick<
  ModelAliasSummary,
  | 'input_modalities'
  | 'output_modalities'
  | 'supports_structured_output'
  | 'supports_tools'
  | 'max_context_tokens'
  | 'max_output_tokens'
  | 'thinking_enabled'
  | 'reasoning_efforts'
  | 'entry_protocols'
> = {
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages']
};

const aliasGpt: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'openai',
  description: '',
  status: 'active',
  target_count: 1,
  is_listed: true,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  ...defaultCapabilities,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const aliasQwen: ModelAliasSummary = {
  id: 'alias-2',
  name: 'qwen-max',
  provider_id: null,
  provider_name: '',
  owned_by: 'alibaba',
  description: '',
  status: 'active',
  target_count: 0,
  is_listed: false,
  active_version_id: 'ver-2',
  active_version: 'v1',
  version_count: 1,
  ...defaultCapabilities,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-1',
  name: 'openai-main',
  base_url: 'https://api.openai.com',
  protocol_base_urls: {},
  weight: 5,
  status: 'active',
  remark: '',
  key_count: 1,
  auth_config: {
    auth_type: 'none',
    auth_header_name: null,
    auth_value_prefix: null,
    extra_headers: []
  },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const gptTarget: RouteTargetSummary = {
  id: 'target-1',
  alias_id: 'alias-1',
  version_id: 'ver-1',
  version: 'v1',
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  provider_code: 'openai',
  channel_status: 'active',
  upstream_model: 'gpt-4o-2024-08-06',
  priority: 100,
  weight: 1,
  protocols: ['openai_chat'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const price: ModelPriceSummary = {
  id: 'price-1',
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  currency: 'USD',
  tier_scheme: { levels: [] },
  schedule_id: null,
  schedule_name: null,
  schedule: {},
  items: [
    {
      id: 'item-1',
      item_code: 'text_input',
      per_units: 1000000,
      prices: { default: 2500000 },
      cost_prices: { default: 0 },
      cost_mode: 'computed',
      cost_mapping: {},
      status: 'active'
    }
  ],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const group: GroupSummary = {
  id: 'group-1',
  name: 'vip',
  multiplier_bp: 12000,
  description: '',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const groupBasic: GroupSummary = {
  id: 'group-2',
  name: 'basic',
  multiplier_bp: 8000,
  description: '',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const handleFetch = async (
  input: RequestInfo | URL,
  init?: RequestInit,
  createdGroups?: unknown[]
): Promise<Response> => {
  const url = String(input);
  const method = init?.method ?? 'GET';
  if (url === '/api/admin/v1/auth/me') {
    return jsonResponse(adminUser);
  }
  if (url.startsWith('/api/admin/v1/models?')) {
    return jsonResponse({
      items: [aliasGpt, aliasQwen],
      total: 2,
      page: 1,
      page_size: 20
    });
  }
  if (
    url.startsWith('/api/admin/v1/models/') &&
    url.endsWith('/versions') &&
    method === 'GET'
  ) {
    const aliasIdForVersions = url
      .replace('/api/admin/v1/models/', '')
      .replace('/versions', '');
    return jsonResponse({
      items: [
        {
          id: aliasIdForVersions === 'alias-2' ? 'ver-2' : 'ver-1',
          alias_id: aliasIdForVersions,
          version: 'v1',
          description: '',
          status: 'active',
          activated_at: '2026-12-25T01:00:00Z',
          route_count: aliasIdForVersions === 'alias-1' ? 1 : 0,
          price_summary: {
            has_price: aliasIdForVersions === 'alias-1',
            currency: aliasIdForVersions === 'alias-1' ? 'USD' : null,
            item_count: aliasIdForVersions === 'alias-1' ? 1 : 0
          },
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        }
      ]
    });
  }
  if (url === '/api/admin/v1/models/alias-1/targets' && method === 'GET') {
    return jsonResponse({ items: [gptTarget] });
  }
  if (url === '/api/admin/v1/models/alias-2/targets' && method === 'GET') {
    return jsonResponse({ items: [] });
  }
  if (url.startsWith('/api/admin/v1/route-targets?')) {
    const aliasFilter = new URL(url, 'http://localhost').searchParams.get(
      'alias_id'
    );
    if (aliasFilter === 'alias-2') {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    return jsonResponse({
      items: [
        {
          id: 'target-1',
          alias_id: 'alias-1',
          alias_name: 'gpt-4o',
          version_id: 'ver-1',
          version: 'v1',
          is_active_version: true,
          channel_id: 'channel-1',
          channel_name: 'openai-main',
          channel_base_url: 'https://api.openai.com',
          upstream_model: 'gpt-4o-2024-08-06',
          protocols: ['openai_chat'],
          priority: 100,
          weight: 1,
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        }
      ],
      total: 1,
      page: 1,
      page_size: 20
    });
  }
  if (url.startsWith('/api/admin/v1/channels?')) {
    return jsonResponse({
      items: [channel],
      total: 1,
      page: 1,
      page_size: 100
    });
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
  if (url.startsWith('/api/admin/v1/models/prices?')) {
    return jsonResponse({
      items: [price],
      total: 1,
      page: 1,
      page_size: 20
    });
  }
  if (url.startsWith('/api/admin/v1/billing-items?')) {
    return jsonResponse({
      items: [
        {
          id: 'bi-1',
          code: 'text_input',
          name: '文本输入',
          unit: 'token',
          category: 'input',
          description: '',
          status: 'active',
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        }
      ],
      total: 1,
      page: 1,
      page_size: 100
    });
  }
  if (url === '/api/admin/v1/billing-schedules') {
    return jsonResponse({ items: [] });
  }
  if (url.startsWith('/api/admin/v1/groups?')) {
    return jsonResponse({
      items: [group, groupBasic],
      total: 2,
      page: 1,
      page_size: 20
    });
  }
  if (url === '/api/admin/v1/groups' && method === 'POST') {
    const body = JSON.parse(String(init?.body)) as {
      name: string;
      multiplier_bp: number;
      description: string;
      status: GroupSummary['status'];
    };
    createdGroups?.push(body);
    return jsonResponse(
      {
        ...group,
        id: 'group-2',
        name: body.name,
        multiplier_bp: body.multiplier_bp
      },
      201
    );
  }
  throw new Error(`unexpected fetch ${method} ${url}`);
};

it('模型别名表单拦截必填与非法字符', async () => {
  vi.stubGlobal('fetch', vi.fn((input, init) => handleFetch(input, init)));
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(
    await screen.findByRole('heading', { name: '模型管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建模型别名' }));
  fireEvent.click(await screen.findByRole('button', { name: /^创\s*建$/ }));
  expect(await screen.findByText('请输入模型别名')).toBeInTheDocument();

  fireEvent.change(screen.getByRole('textbox', { name: '模型别名' }), {
    target: { value: 'bad name!' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await screen.findByText(
      '模型别名仅支持字母、数字与 . _ / - 字符（最多 64 个字符，以字母或数字开头）'
    )
  ).toBeInTheDocument();
}, 60000);

it('价格配置抽屉展示元单位辅助文案并校验金额格式', async () => {
  vi.stubGlobal('fetch', vi.fn((input, init) => handleFetch(input, init)));
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  const gptRow = (await screen.findByText('gpt-4o')).closest('tr');
  if (!gptRow) {
    throw new Error('alias row missing');
  }
  fireEvent.click(within(gptRow).getByRole('button', { name: '价格配置' }));

  const drawer = within(await screen.findByRole('dialog'));
  const saleInput = await drawer.findByLabelText('售价 default 1');
  expect(
    drawer.getByText(
      '价格以定价币种元为单位输入（最多 6 位小数，1 元 = 1,000,000 micro，按 per_units 计价）'
    )
  ).toBeInTheDocument();
  expect(drawer.getByText('售价（default）· 元')).toBeInTheDocument();
  expect(drawer.getByText('成本（default）· 元')).toBeInTheDocument();
  expect(saleInput).toHaveValue('2.5');
  expect(drawer.getByRole('combobox', { name: '币种' })).toBeInTheDocument();
  fireEvent.change(saleInput, { target: { value: '0.1234567' } });
  fireEvent.click(
    drawer.getByRole('button', { name: /^保\s*存\s*修\s*改$/ })
  );
  expect(
    await drawer.findByText(
      '第 1 行售价：金额需为 0 到 1000000000 元之间（最多 6 位小数）'
    )
  ).toBeInTheDocument();
}, 60000);

it('分组列表展示倍率并在提交时换算为万分比', async () => {
  const createdGroups: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn((input, init) => handleFetch(input, init, createdGroups))
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('tab', { name: '租户分组' }));
  expect(await screen.findByText('1.2×')).toBeInTheDocument();
  expect(screen.getByText('0.8×')).toBeInTheDocument();
  expect(screen.getByText('vip')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建分组' }));
  fireEvent.change(await screen.findByLabelText('分组名称'), {
    target: { value: 'staff' }
  });
  fireEvent.change(screen.getByLabelText('分组倍率'), {
    target: { value: '1.5' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createdGroups).toHaveLength(1));
  expect(createdGroups[0]).toEqual({
    name: 'staff',
    multiplier_bp: 15000,
    description: '',
    status: 'active'
  });

  await waitFor(() =>
    expect(screen.queryByLabelText('分组名称')).not.toBeInTheDocument()
  );
  fireEvent.click(screen.getByRole('button', { name: '新建分组' }));
  fireEvent.change(await screen.findByLabelText('分组名称'), {
    target: { value: 'discount' }
  });
  fireEvent.change(screen.getByLabelText('分组倍率'), {
    target: { value: '0.8' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createdGroups).toHaveLength(2));
  expect(createdGroups[1]).toEqual({
    name: 'discount',
    multiplier_bp: 8000,
    description: '',
    status: 'active'
  });
}, 60000);

it('模型列表无路由目标入口且独立页仍可按模型预选', async () => {
  vi.stubGlobal('fetch', vi.fn((input, init) => handleFetch(input, init)));
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const modelsView = renderAdmin('/models');
  const qwenRow = (await screen.findByText('qwen-max')).closest('tr');
  const gptRow = (await screen.findByText('gpt-4o')).closest('tr');
  if (!qwenRow || !gptRow) {
    throw new Error('alias row missing');
  }
  expect(
    within(qwenRow).queryByRole('button', { name: '模型路由' })
  ).not.toBeInTheDocument();
  expect(
    within(gptRow).queryByRole('button', { name: '模型路由' })
  ).not.toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '' });
  expect(
    within(sidebar).getByRole('menuitem', { name: '模型路由' })
  ).toBeInTheDocument();
  modelsView.unmount();

  const qwenView = renderAdmin('/route-targets?alias_id=alias-2');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();
  expect(screen.getByTitle('qwen-max（alibaba）')).toBeInTheDocument();
  qwenView.unmount();

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(await screen.findByText('openai-main')).toBeInTheDocument();
  expect(
    screen.queryByText('openai-main（api.openai.com）')
  ).not.toBeInTheDocument();
  expect(screen.queryByText('gpt-4o-2024-08-06')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: '上游模型' })
  ).not.toBeInTheDocument();
  expect(screen.getByText('OpenAI Chat')).toBeInTheDocument();
  expect(screen.getByText('100')).toBeInTheDocument();
}, 60000);
