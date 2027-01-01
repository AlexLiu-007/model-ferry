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
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-039' }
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

const chooseOption = async (ariaLabel: string, optionTitle: string) => {
  const combobox = screen.getByRole('combobox', { name: ariaLabel });
  if (combobox.getAttribute('aria-expanded') !== 'true') {
    fireEvent.mouseDown(combobox);
  }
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

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const providers = [
  {
    id: 'provider-openai',
    code: 'openai',
    name: 'OpenAI',
    status: 'active',
    remark: '',
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'provider-anthropic',
    code: 'anthropic',
    name: 'Anthropic',
    status: 'active',
    remark: '',
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  }
];

const alias = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-openai',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '',
  status: 'active',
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
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channels = [
  {
    id: 'channel-a',
    name: 'channel-a',
    base_url: 'https://a.example.com/v1',
    weight: 1,
    status: 'active',
    remark: '',
    key_count: 0,
    auth_config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      extra_headers: []
    },
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'channel-b',
    name: 'channel-b',
    base_url: 'https://b.example.com/v1',
    weight: 2,
    status: 'active',
    remark: '',
    key_count: 0,
    auth_config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      extra_headers: []
    },
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'channel-b2',
    name: 'channel-b',
    base_url: 'https://b2.example.com/v1',
    weight: 1,
    status: 'active',
    remark: '',
    key_count: 0,
    auth_config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      extra_headers: []
    },
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'channel-disabled',
    name: 'channel-disabled',
    base_url: 'https://disabled.example.com/v1',
    weight: 1,
    status: 'disabled',
    remark: '',
    key_count: 0,
    auth_config: {
      auth_type: 'none',
      auth_header_name: null,
      auth_value_prefix: null,
      extra_headers: []
    },
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  }
];

it('模型别名表单使用供应商下拉并提交 provider_id，编辑回显供应商', async () => {
  const createBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: providers,
          total: providers.length,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...alias,
            id: 'alias-created',
            name: body.name,
            provider_id: body.provider_id,
            provider_name: 'Anthropic',
            owned_by: 'Anthropic'
          },
          201
        );
      }
      if (url === '/api/admin/v1/models/alias-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        return jsonResponse({ ...alias, ...body });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  expect(await screen.findByText('OpenAI')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建模型别名' }));
  fireEvent.change(
    await screen.findByRole('textbox', { name: '模型别名' }),
    {
      target: { value: 'Claude-3-5' }
    }
  );
  expect(screen.queryByLabelText('归属方（owned_by）')).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(await screen.findByText('请选择归属方')).toBeInTheDocument();

  await chooseOption('归属方', 'Anthropic（anthropic）');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    name: 'claude-3-5',
    provider_id: 'provider-anthropic',
    description: '',
    status: 'active',
    input_modalities: ['text'],
    output_modalities: ['text'],
    supports_structured_output: false,
    supports_tools: false,
    max_context_tokens: 1000000,
    max_output_tokens: 128000,
    thinking_enabled: true,
    reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
    entry_protocols: [
      'openai_chat',
      'openai_responses',
      'anthropic_messages',
      'gemini_generate_content'
    ]
  });
  expect(createBodies[0]).not.toHaveProperty('owned_by');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const row = (await screen.findByText('gpt-4o')).closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  fireEvent.click(within(row).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(await dialog.findByText('OpenAI（openai）')).toBeInTheDocument();
  expect(dialog.getByLabelText('模型别名')).toBeDisabled();
  expect(dialog.getByText('创建后不可修改')).toBeInTheDocument();
  fireEvent.change(dialog.getByLabelText('模型描述'), {
    target: { value: 'updated' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));

  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    provider_id: 'provider-openai',
    description: 'updated',
    status: 'active',
    input_modalities: ['text'],
    output_modalities: ['text'],
    supports_structured_output: false,
    supports_tools: false,
    max_context_tokens: 1000000,
    max_output_tokens: 128000,
    thinking_enabled: true,
    reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
    entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages']
  });
  expect(patchBodies[0]).not.toHaveProperty('owned_by');
  expect(patchBodies[0]).not.toHaveProperty('name');
}, 60000);

it('渠道表单无供应商与认证配置，创建不提交 auth_config', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url === '/api/admin/v1/channels' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...channels[0],
            id: 'channel-created',
            name: body.name,
            base_url: body.base_url
          },
          201
        );
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '供应商' })).not.toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();
  fireEvent.click(await screen.findByRole('button', { name: '新建渠道' }));
  expect(await screen.findByLabelText('渠道名称')).toBeInTheDocument();
  expect(screen.queryByLabelText('渠道供应商')).not.toBeInTheDocument();
  expect(screen.queryByText('认证配置')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证值前缀')).not.toBeInTheDocument();
  const channelFormLabels = Array.from(
    document.querySelectorAll('.ant-modal .ant-form-item-label label')
  ).map((element) => element.textContent?.trim());
  expect(channelFormLabels).toEqual([
    '渠道名称',
    'Base URL',
    '各协议 Base URL（可选覆盖）',
    '首个密钥',
    '成本折扣',
    '状态',
    '备注'
  ]);
  expect(screen.queryByLabelText('渠道权重')).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('渠道名称'), {
    target: { value: 'new-channel' }
  });
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'https://new.example.com/v1' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    name: 'new-channel',
    base_url: 'https://new.example.com/v1',
    protocol_base_urls: {},
    cost_discount_bp: 10000,
    status: 'active',
    remark: ''
  });
  expect(createBodies[0]).not.toHaveProperty('provider_id');
  expect(createBodies[0]).not.toHaveProperty('auth_config');
}, 60000);

it('供应商表单无认证配置且提交不含 auth_config', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/providers?') && method === 'GET') {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url === '/api/admin/v1/providers' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            id: 'provider-created',
            code: body.code,
            name: body.name,
            status: body.status,
            remark: body.remark,
            created_at: '2026-12-25T01:00:00Z',
            updated_at: '2026-12-25T01:00:00Z'
          },
          201
        );
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/providers');
  expect(
    await screen.findByRole('heading', { name: '供应商' })
  ).toBeInTheDocument();
  fireEvent.click(await screen.findByRole('button', { name: '新建供应商' }));
  expect(await screen.findByLabelText('供应商标识')).toBeInTheDocument();
  expect(screen.queryByText('认证配置')).not.toBeInTheDocument();
  expect(screen.queryByText('默认认证配置')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证类型')).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('供应商标识'), {
    target: { value: 'anthropic' }
  });
  fireEvent.change(screen.getByLabelText('供应商名称'), {
    target: { value: 'Anthropic' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    code: 'anthropic',
    name: 'Anthropic',
    status: 'active',
    remark: ''
  });
  expect(createBodies[0]).not.toHaveProperty('auth_config');
}, 60000);

it('路由目标渠道下拉列出全部 active 渠道且不显示供应商', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions' &&
        method === 'GET'
      ) {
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
              price_summary: { has_price: false, currency: null, item_count: 0 },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: channels,
          total: channels.length,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'GET') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: [],
          total: 0,
          page: 1,
          page_size: 20
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        const targets = (body.targets ?? []) as Array<Record<string, unknown>>;
        return jsonResponse({
          items: targets.map((target, index) => ({
            id: `target-${index + 1}`,
            alias_id: 'alias-1',
            version_id: body.version_id,
            channel_id: target.channel_id,
            channel_name: 'channel-b',
            provider_code: 'openai',
            channel_status: 'active',
            upstream_model: target.upstream_model,
            protocols: target.protocols,
            priority: target.priority,
            weight: target.weight,
            created_at: '2026-12-25T01:00:00Z',
            updated_at: '2026-12-25T01:00:00Z'
          }))
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const routeDialog = within(await screen.findByRole('dialog'));
  expect(routeDialog.getByTitle('gpt-4o（OpenAI）')).toBeInTheDocument();

  await waitFor(() =>
    expect(routeDialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  fireEvent.change(routeDialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-2024-08-06' }
  });
  fireEvent.mouseDown(screen.getByRole('combobox', { name: '路由渠道' }));
  expect(
    await screen.findByTitle('channel-a（a.example.com）')
  ).toBeInTheDocument();
  expect(screen.getByTitle('channel-b（b.example.com）')).toBeInTheDocument();
  expect(screen.getByTitle('channel-b（b2.example.com）')).toBeInTheDocument();
  expect(
    screen.queryByTitle('channel-disabled（disabled.example.com）')
  ).not.toBeInTheDocument();
  const providerOptions = Array.from(
    document.querySelectorAll('.ant-select-item-option')
  ).filter((element) =>
    /openai|anthropic/i.test(element.getAttribute('title') ?? '')
  );
  expect(providerOptions).toHaveLength(0);
  fireEvent.click(screen.getByTitle('channel-b（b.example.com）'));
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-b',
        upstream_model: 'gpt-4o-2024-08-06',
        priority: 100,
        weight: 1,
        is_canary: false,
        protocols: ['openai_chat'],
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      }
    ]
  });
  expect(createBodies[0]).not.toHaveProperty('transform');
  expect(createBodies[0]).not.toHaveProperty('capabilities');
}, 120000);

const stubRouteTargetsFetch = (
  createBodies: Record<string, unknown>[]
) =>
  vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/models?')) {
      return jsonResponse({
        items: [alias],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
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
            price_summary: { has_price: false, currency: null, item_count: 0 },
            created_at: '2026-12-25T01:00:00Z',
            updated_at: '2026-12-25T01:00:00Z'
          }
        ]
      });
    }
    if (url.startsWith('/api/admin/v1/channels?')) {
      return jsonResponse({
        items: channels,
        total: channels.length,
        page: 1,
        page_size: 100
      });
    }
    if (url.startsWith('/api/admin/v1/route-targets?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    if (
      url === '/api/admin/v1/models/alias-1/targets/batch' &&
      method === 'PUT'
    ) {
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      createBodies.push(body);
      const targets = (body.targets ?? []) as Array<Record<string, unknown>>;
      return jsonResponse({
        items: targets.map((target, index) => ({
          id: `target-${index + 1}`,
          alias_id: 'alias-1',
          version_id: body.version_id,
          channel_id: target.channel_id,
          channel_name: 'channel',
          provider_code: 'openai',
          channel_status: 'active',
          upstream_model: target.upstream_model,
          protocols: target.protocols,
          priority: target.priority,
          weight: target.weight,
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        }))
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });

it('路由目标抽屉按渠道行依次创建多条路由目标', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const createBodies: Record<string, unknown>[] = [];
  vi.stubGlobal('fetch', stubRouteTargetsFetch(createBodies));
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  expect(dialog.queryByText('变换方式')).not.toBeInTheDocument();
  expect(dialog.queryByText('能力覆盖（可选）')).not.toBeInTheDocument();
  expect(dialog.getByText('渠道 1')).toBeInTheDocument();
  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-2024-08-06' }
  });
  fireEvent.change(dialog.getByLabelText('路由优先级'), {
    target: { value: '10' }
  });
  fireEvent.change(dialog.getByLabelText('路由权重'), {
    target: { value: '7' }
  });
  await chooseOption('路由渠道', 'channel-b（b.example.com）');
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(
      dialog.getByTestId('route-target-channel-row-2')
    ).toBeInTheDocument()
  );
  expect(dialog.getByLabelText('路由优先级 2')).toHaveValue('11');
  fireEvent.change(dialog.getByLabelText('上游模型名 2'), {
    target: { value: 'gpt-4o-2024-08-06' }
  });
  await chooseOption('路由渠道 2', 'channel-a（a.example.com）');
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-b',
        upstream_model: 'gpt-4o-2024-08-06',
        priority: 10,
        weight: 7,
        is_canary: false,
        protocols: ['openai_chat'],
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      },
      {
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o-2024-08-06',
        priority: 11,
        weight: 1,
        is_canary: false,
        protocols: ['openai_chat'],
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      }
    ]
  });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('路由目标抽屉中新增行优先级自动递增超过 1000 会提示校验错误且不创建', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const createBodies: Record<string, unknown>[] = [];
  vi.stubGlobal('fetch', stubRouteTargetsFetch(createBodies));
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-2024-08-06' }
  });
  fireEvent.change(dialog.getByLabelText('路由优先级'), {
    target: { value: '1000' }
  });
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByLabelText('路由优先级 2')).toHaveValue('1001')
  );
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));

  expect(
    (await screen.findAllByText('优先级需在 0 到 1000 之间')).length
  ).toBeGreaterThan(0);
  expect(createBodies).toHaveLength(0);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('模型页不再显示独立模型折扣 Tab 与用量映射入口', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(
    await screen.findByRole('heading', { name: '模型管理' })
  ).toBeInTheDocument();
  expect(screen.queryAllByRole('tab')).toHaveLength(0);
  expect(
    screen.queryByRole('tab', { name: '模型折扣' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '租户折扣' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '用量映射' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '用量字段映射' })
  ).not.toBeInTheDocument();
}, 60000);

it('系统设置 Tabs 无计费项且含供应商，渠道页无供应商 Tab', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const settingsView = renderAdmin('/settings');
  expect(
    await screen.findByRole('heading', { name: '系统设置' })
  ).toBeInTheDocument();
  const tabs = await screen.findAllByRole('tab');
  expect(tabs.map((tab) => tab.textContent)).toEqual([
    '基础设置',
    '配置版本'
  ]);
  const settingsSidebar = screen.getByRole('menu', { name: '管理端导航' });
  for (const title of ['渠道与模型', '用量计费']) {
    const groupTitle = within(settingsSidebar)
      .getByText(title)
      .closest<HTMLElement>('.ant-menu-submenu-title');
    if (groupTitle?.getAttribute('aria-expanded') === 'false') {
      fireEvent.click(groupTitle);
    }
  }
  expect(
    within(settingsSidebar).getByRole('menuitem', { name: /供应商/ })
  ).toBeInTheDocument();
  expect(
    within(settingsSidebar).getByText('租户')
  ).toBeInTheDocument();
  expect(
    within(settingsSidebar).getByText('用量计费')
  ).toBeInTheDocument();
  expect(
    within(settingsSidebar).getByRole('menuitem', { name: /计费项/ })
  ).toBeInTheDocument();
  settingsView.unmount();

  renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  const analyticsTitle = within(sidebar)
    .getByText('用量计费')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  if (analyticsTitle?.getAttribute('aria-expanded') === 'false') {
    fireEvent.click(analyticsTitle);
  }
  expect(
    within(sidebar).getByRole('menuitem', { name: /计费项/ })
  ).toBeInTheDocument();
}, 60000);
