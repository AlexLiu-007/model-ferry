import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import type { ReactNode } from 'react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { BillingPreviewResponse } from '../api/billing';
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import type { RouteTargetSummary } from '../api/route-targets';
import type { SettingsResponse } from '../api/settings';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AuthContext } from '../auth/AuthContext';
import { ChannelsTab } from '../features/channels/ChannelsTab';
import { BillingPreviewDrawer } from '../features/models/BillingPreviewDrawer';
import { UsageMappingsTab } from '../features/models/UsageMappingsTab';
import { RouteTargetsPage } from '../features/route-targets/RouteTargetsPage';
import { BasicSettingsTab } from '../features/settings/BasicSettingsTab';
import { FxSettingsTab } from '../features/settings/FxSettingsTab';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-040' }
  });

const superAdmin = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'super_admin' as const,
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const renderWithProviders = (ui: ReactNode) =>
  render(
    <MemoryRouter
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AuthContext.Provider
          value={{
            user: superAdmin,
            initializing: false,
            login: async () => undefined,
            logout: async () => undefined
          }}
        >
          {ui}
        </AuthContext.Provider>
      </AppProviders>
    </MemoryRouter>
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

const alias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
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
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-a',
  name: 'channel-a',
  base_url: 'https://api.deepseek.com',
  protocol_base_urls: {
    anthropic_messages: 'https://api.deepseek.com/anthropic'
  },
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
};

const target: RouteTargetSummary = {
  id: 'target-1',
  alias_id: 'alias-1',
  version_id: 'ver-1',
  version: 'v1',
  channel_id: 'channel-a',
  channel_name: 'channel-a',
  provider_code: 'deepseek',
  channel_status: 'active',
  upstream_model: 'deepseek-chat',
  priority: 100,
  weight: 1,
  transform: 'passthrough',
  capabilities: [],
  protocols: ['openai_chat', 'ark_images'],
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
  items: [],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('路由目标支持上游协议多选（默认 openai_chat）并在列表展示协议集合', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 100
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
              route_count: 1,
              price_summary: {
                has_price: true,
                currency: 'USD',
                item_count: 1
              },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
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
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'GET') {
        return jsonResponse({ items: [target] });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: [
            {
              id: 'target-1',
              alias_id: 'alias-1',
              alias_name: 'gpt-4o',
              version_id: 'ver-1',
              version: 'v1',
              is_active_version: true,
              channel_id: 'channel-a',
              channel_name: 'channel-a',
              channel_base_url: 'https://api.deepseek.com',
              upstream_model: 'deepseek-chat',
              protocols: ['openai_chat', 'ark_images'],
              transform: 'passthrough',
              priority: 100,
              weight: 1,
              capabilities: [],
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...target,
            id: 'target-created',
            version_id: String(body.version_id),
            upstream_model: body.upstream_model,
            protocols: body.protocols
          },
          201
        );
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(<RouteTargetsPage />);
  expect(await screen.findByText('OpenAI Chat')).toBeInTheDocument();
  expect(screen.getByText('Seedream 图片')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建路由目标' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  await chooseOption('模型别名', 'gpt-4o（OpenAI）');
  await chooseOption('上游协议', 'Anthropic Messages');
  await chooseOption('路由渠道', 'channel-a（api.deepseek.com）');
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'deepseek-chat' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toMatchObject({
    version_id: 'ver-1',
    channel_id: 'channel-a',
    upstream_model: 'deepseek-chat',
    protocols: ['openai_chat', 'anthropic_messages']
  });
}, 60000);

it('渠道表单支持各协议 Base URL 动态行、提交与编辑回显', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({
          items: [channel],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/channels' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...channel,
            id: 'channel-created',
            name: body.name,
            base_url: body.base_url,
            protocol_base_urls: body.protocol_base_urls
          },
          201
        );
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(<ChannelsTab />);
  const row = (await screen.findByText('channel-a')).closest('tr');
  if (!row) {
    throw new Error('channel row missing');
  }
  expect(within(row).getByText('Anthropic Messages')).toBeInTheDocument();
  expect(
    within(row).getByText('https://api.deepseek.com/anthropic')
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));
  const createDialog = within(await screen.findByRole('dialog'));
  expect(createDialog.queryByText('认证配置')).not.toBeInTheDocument();
  expect(createDialog.queryByLabelText('认证类型')).not.toBeInTheDocument();
  fireEvent.change(createDialog.getByLabelText('渠道名称'), {
    target: { value: 'deepseek' }
  });
  fireEvent.change(createDialog.getByLabelText('Base URL'), {
    target: { value: 'https://api.deepseek.com' }
  });
  fireEvent.click(
    createDialog.getByRole('button', { name: '添加协议 Base URL' })
  );
  await chooseOption('协议 Base URL 协议 1', 'Anthropic Messages');
  fireEvent.change(createDialog.getByLabelText('协议 Base URL 1'), {
    target: { value: 'https://api.deepseek.com/anthropic' }
  });
  fireEvent.click(createDialog.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toMatchObject({
    name: 'deepseek',
    base_url: 'https://api.deepseek.com',
    protocol_base_urls: {
      anthropic_messages: 'https://api.deepseek.com/anthropic'
    }
  });
  expect(createBodies[0]).not.toHaveProperty('auth_config');

  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  const refreshedRow = (await screen.findByText('channel-a')).closest('tr');
  if (!refreshedRow) {
    throw new Error('channel row missing');
  }
  fireEvent.click(within(refreshedRow).getByRole('button', { name: '编辑' }));
  const editDialog = within(await screen.findByRole('dialog'));
  expect(editDialog.getByLabelText('协议 Base URL 1')).toHaveValue(
    'https://api.deepseek.com/anthropic'
  );
  expect(editDialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(editDialog.queryByText('认证配置')).not.toBeInTheDocument();
}, 60000);

it('用量字段映射支持协议模板/模型别名覆盖作用域与按协议应用模板', async () => {
  const listUrls: string[] = [];
  const postBodies: unknown[] = [];
  const applyBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 100
        });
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
      if (url.startsWith('/api/admin/v1/usage-mappings?') && method === 'GET') {
        listUrls.push(url);
        return jsonResponse({
          items: [
            {
              id: 'map-1',
              protocol_code: 'openai_chat',
              alias_id: null,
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
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        return jsonResponse(
          {
            id: 'map-2',
            protocol_code: body.protocol_code ?? null,
            alias_id: body.alias_id ?? null,
            item_code: body.item_code,
            config: body.config,
            status: body.status,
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
  expect(screen.getByRole('radio', { name: '协议模板' })).toBeChecked();

  await chooseOption('映射作用域对象', 'OpenAI Chat');
  expect(await screen.findByText('usage.prompt_tokens')).toBeInTheDocument();
  expect(listUrls[listUrls.length - 1]).toContain('protocol_code=openai_chat');

  fireEvent.click(screen.getByRole('button', { name: '新增字段映射' }));
  await screen.findByRole('dialog');
  await chooseOption('映射计量项', 'text_input（文本输入）');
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
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(screen.getByRole('button', { name: '应用内置模板' }));
  const templateDialog = within(await screen.findByRole('dialog'));
  expect(
    templateDialog.getByRole('radio', { name: '协议模板' })
  ).toBeChecked();
  await chooseOption('模板协议', 'OpenAI Chat（openai_chat，1 项）');
  fireEvent.click(templateDialog.getByRole('button', { name: '应用模板' }));
  await waitFor(() => expect(applyBodies).toHaveLength(1));
  expect(applyBodies[0]).toEqual({ protocol_code: 'openai_chat' });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(screen.getByRole('radio', { name: '模型别名覆盖' }));
  await chooseOption('映射作用域对象', 'gpt-4o');
  await waitFor(() =>
    expect(listUrls[listUrls.length - 1]).toContain('alias_id=alias-1')
  );

  fireEvent.click(screen.getByRole('button', { name: '应用内置模板' }));
  const aliasDialog = within(await screen.findByRole('dialog'));
  fireEvent.click(
    aliasDialog.getByRole('radio', { name: '模型别名覆盖' })
  );
  await chooseOption('模板协议', 'OpenAI Chat（openai_chat，1 项）');
  await chooseOption('模板目标对象', 'gpt-4o');
  fireEvent.click(aliasDialog.getByRole('button', { name: '应用模板' }));
  await waitFor(() => expect(applyBodies).toHaveLength(2));
  expect(applyBodies[1]).toEqual({
    protocol_code: 'openai_chat',
    alias_id: 'alias-1'
  });
  expect(applyBodies[1]).not.toHaveProperty('provider_id');
}, 60000);

it('计费试算可选协议并提交 protocol、结果展示响应协议', async () => {
  const previewRequests: unknown[] = [];
  const previewResponse: BillingPreviewResponse = {
    protocol: 'anthropic_messages',
    charge: {
      alias_id: 'alias-1',
      pricing_currency: 'USD',
      total_pricing_micro: 0,
      charge_cny_micro: 0,
      cost_cny_micro: 0,
      margin_cny_micro: 0,
      lines: []
    }
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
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
              route_count: 1,
              price_summary: {
                has_price: true,
                currency: 'USD',
                item_count: 0
              },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url === '/api/admin/v1/billing/preview' && method === 'POST') {
        previewRequests.push(JSON.parse(String(init?.body)));
        return jsonResponse(previewResponse);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  renderWithProviders(
    <BillingPreviewDrawer record={price} onClose={() => undefined} />
  );
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.queryByLabelText('试算供应商')).not.toBeInTheDocument();
  expect(
    dialog.getByRole('combobox', { name: '试算协议' })
  ).toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(1));
  expect(previewRequests[0]).not.toHaveProperty('protocol');
  expect(previewRequests[0]).toMatchObject({
    alias_id: 'alias-1',
    version_id: 'ver-1'
  });
  expect(
    await dialog.findByText('Anthropic Messages（anthropic_messages）')
  ).toBeInTheDocument();

  await chooseOption('试算协议', 'Anthropic Messages');
  fireEvent.click(dialog.getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(2));
  expect(previewRequests[1]).toMatchObject({
    alias_id: 'alias-1',
    version_id: 'ver-1',
    protocol: 'anthropic_messages'
  });
}, 60000);

it('基础设置门户开放注册与门户成员邀请两个开关位于同一行', async () => {
  const patchBodies: unknown[] = [];
  const settingsResponse: SettingsResponse = {
    items: [
      {
        key: 'platform_name',
        value: '模渡测试',
        type: 'string',
        description: '平台名称',
        default_value: '模渡',
        updated_by: null,
        updated_at: null
      },
      {
        key: 'portal_registration_enabled',
        value: true,
        type: 'boolean',
        description: '门户开放注册',
        default_value: true,
        updated_by: null,
        updated_at: null
      },
      {
        key: 'portal_invite_enabled',
        value: true,
        type: 'boolean',
        description: '门户成员邀请',
        default_value: true,
        updated_by: null,
        updated_at: null
      }
    ]
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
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
    })
  );

  renderWithProviders(<BasicSettingsTab />);
  await waitFor(() =>
    expect(screen.getByLabelText('平台名称')).toHaveValue('模渡测试')
  );
  const registrationSwitch = await screen.findByRole('switch', {
    name: '门户开放注册'
  });
  const inviteSwitch = screen.getByRole('switch', { name: '门户成员邀请' });
  const registrationCol = registrationSwitch
    .closest('.ant-form-item')
    ?.closest('.ant-col');
  const inviteCol = inviteSwitch.closest('.ant-form-item')?.closest('.ant-col');
  expect(registrationCol).not.toBeNull();
  expect(inviteCol).not.toBeNull();
  const row = registrationCol?.parentElement;
  expect(row).not.toBeNull();
  expect(row).toBe(inviteCol?.parentElement);
  expect(row).toHaveClass('ant-row');
  expect(row).toContainElement(registrationSwitch);
  expect(row).toContainElement(inviteSwitch);
  const columns = row?.children ?? [];
  expect(columns).toHaveLength(2);

  fireEvent.click(inviteSwitch);
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    values: {
      platform_name: '模渡测试',
      portal_registration_enabled: true,
      portal_invite_enabled: false
    }
  });
}, 60000);

it('汇率设置显示默认汇率源 URL 的 placeholder 与说明', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/holidays?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  renderWithProviders(<FxSettingsTab />);
  const urlInput = await screen.findByLabelText('汇率源 URL');
  await waitFor(() => expect(urlInput).toHaveValue(''));
  expect(urlInput).toHaveAttribute(
    'placeholder',
    'https://open.er-api.com/v6/latest/USD'
  );
  expect(
    screen.getByText(
      /默认 https:\/\/open\.er-api\.com\/v6\/latest\/USD.*留空表示未配置/
    )
  ).toBeInTheDocument();
}, 60000);
