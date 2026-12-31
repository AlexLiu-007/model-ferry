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
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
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
  protocols: ['openai_chat', 'ark_images'],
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
  expect(screen.getByText('channel-a')).toBeInTheDocument();
  expect(screen.queryByText(/api\.deepseek\.com/)).not.toBeInTheDocument();
  expect(screen.queryByText('deepseek-chat')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: '上游模型' })
  ).not.toBeInTheDocument();
  expect(screen.getByLabelText('搜索模型路由')).toHaveAttribute(
    'placeholder',
    '搜索模型别名/渠道'
  );

  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  const protocolSelect = dialog
    .getByRole('combobox', { name: '上游协议' })
    .closest('.ant-select') as HTMLElement;
  expect(within(protocolSelect).getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.queryByText('变换方式')).not.toBeInTheDocument();
  expect(dialog.queryByText('能力覆盖（可选）')).not.toBeInTheDocument();
  expect(dialog.getByText('渠道 1')).toBeInTheDocument();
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
    protocols: ['openai_chat', 'anthropic_messages'],
    normalize_targets: { openai_responses: 'openai_chat' }
  });
  expect(createBodies[0]).not.toHaveProperty('transform');
  expect(createBodies[0]).not.toHaveProperty('capabilities');
}, 120000);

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
      portal_invite_enabled: false,
      platform_rate_limit_enabled: true,
      platform_default_rpm_limit: 100,
      platform_default_tpm_limit: 1000000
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
  const fxUrlField = screen.getByText('汇率源 URL').closest('.ant-form-item');
  const fxUrlHelp = fxUrlField?.querySelector('.ant-form-item-tooltip');
  if (!fxUrlHelp) {
    throw new Error('汇率源 URL 字段说明图标缺失');
  }
  fireEvent.mouseEnter(fxUrlHelp);
  expect(
    await screen.findByText(
      /默认 https:\/\/open\.er-api\.com\/v6\/latest\/USD.*留空表示未配置/
    )
  ).toBeInTheDocument();
}, 60000);
