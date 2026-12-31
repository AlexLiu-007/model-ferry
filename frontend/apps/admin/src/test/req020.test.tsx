import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import { StrictMode } from 'react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type {
  AuthConfig,
  ChannelSummary,
  UpdateChannelInput
} from '../api/channels';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-020' }
  });

const renderAdmin = (initialEntry: string) =>
  render(
    <MemoryRouter
      initialEntries={[initialEntry]}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <StrictMode>
        <AppProviders queryClient={createAppQueryClient()}>
          <AppRoutes />
        </AppProviders>
      </StrictMode>
    </MemoryRouter>
  );

const chooseOption = async (ariaLabel: string, optionTitle: string) => {
  fireEvent.mouseDown(screen.getByRole('combobox', { name: ariaLabel }));
  const options = await screen.findAllByTitle(optionTitle);
  const option =
    options.find((element) =>
      element.classList.contains('ant-select-item-option')
    ) ?? options[0];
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

const noneAuth: AuthConfig = {
  auth_type: 'none',
  auth_header_name: null,
  auth_value_prefix: null,
  extra_headers: []
};

const bearerAuth: AuthConfig = {
  auth_type: 'bearer',
  auth_header_name: 'Authorization',
  auth_value_prefix: 'Bearer ',
  extra_headers: []
};

const anthropicAuth: AuthConfig = {
  auth_type: 'api_key_header',
  auth_header_name: 'x-api-key',
  auth_value_prefix: '',
  extra_headers: [{ name: 'anthropic-version', value: '2023-06-01' }]
};

const channelWithoutKeys: ChannelSummary = {
  id: 'channel-1',
  name: 'anthropic-main',
  base_url: 'https://api.anthropic.com',
  protocol_base_urls: {},
  weight: 5,
  status: 'active',
  remark: '',
  key_count: 0,
  auth_config: noneAuth,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('供应商表单无认证配置，新建仅提交目录字段', async () => {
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
  expect(screen.queryByText('默认认证配置')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('额外 Header 名')).not.toBeInTheDocument();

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
}, 90000);

it('渠道新增弹窗无供应商与认证配置，可提交首个密钥且创建后默认 Bearer', async () => {
  const createBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  const channels: ChannelSummary[] = [
    { ...channelWithoutKeys, auth_config: bearerAuth }
  ];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({
          items: channels,
          total: channels.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/channels' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as {
          name: string;
          base_url: string;
          auth_config?: AuthConfig;
          initial_secret?: string;
        };
        createBodies.push(body);
        const created: ChannelSummary = {
          ...channelWithoutKeys,
          id: 'channel-created',
          name: body.name,
          base_url: body.base_url,
          key_count: body.initial_secret ? 1 : 0,
          auth_config: bearerAuth
        };
        channels.unshift(created);
        return jsonResponse(created, 201);
      }
      if (
        url === '/api/admin/v1/channels/channel-created' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as UpdateChannelInput;
        patchBodies.push(body);
        const updated: ChannelSummary = {
          ...channels[0],
          name: body.name ?? channels[0].name,
          auth_config: body.auth_config ?? channels[0].auth_config
        };
        channels[0] = updated;
        return jsonResponse(updated);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(await screen.findByText('anthropic-main')).toBeInTheDocument();
  expect(
    within(screen.getByText('anthropic-main').closest('tr')!).queryByText(
      'Anthropic'
    )
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));
  const createDialog = within(await screen.findByRole('dialog'));
  expect(await createDialog.findByLabelText('渠道名称')).toBeInTheDocument();
  expect(screen.queryByLabelText('渠道供应商')).not.toBeInTheDocument();
  expect(createDialog.queryByText('供应商')).not.toBeInTheDocument();
  expect(createDialog.queryByText('认证配置')).not.toBeInTheDocument();
  expect(createDialog.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(createDialog.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  expect(createDialog.queryByLabelText('认证值前缀')).not.toBeInTheDocument();
  expect(
    createDialog.queryByRole('button', { name: '添加额外 Header' })
  ).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('渠道名称'), {
    target: { value: 'anthropic-bearer' }
  });
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'https://api.anthropic.com' }
  });
  fireEvent.change(screen.getByLabelText('首个密钥'), {
    target: { value: 'sk-initial-12345678' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    name: 'anthropic-bearer',
    base_url: 'https://api.anthropic.com',
    protocol_base_urls: {},
    cost_discount_bp: 10000,
    status: 'active',
    remark: '',
    initial_secret: 'sk-initial-12345678'
  });
  expect(createBodies[0]).not.toHaveProperty('provider_id');
  expect(createBodies[0]).not.toHaveProperty('auth_config');
  expect(createBodies[0]).not.toHaveProperty('weight');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const createdRow = (await screen.findByText('anthropic-bearer')).closest(
    'tr'
  );
  if (!createdRow) {
    throw new Error('created channel row missing');
  }
  expect(
    within(createdRow).getByRole('button', { name: '密钥池' })
  ).toBeInTheDocument();
  fireEvent.click(within(createdRow).getByRole('button', { name: '认证配置' }));
  const defaultAuthDialog = within(await screen.findByRole('dialog'));
  expect(await defaultAuthDialog.findByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(defaultAuthDialog.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  fireEvent.click(
    defaultAuthDialog.getByRole('button', { name: /^取\s*消$/ })
  );
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(within(createdRow).getByRole('button', { name: '编辑' }));
  const editDialog = within(await screen.findByRole('dialog'));
  expect(await editDialog.findByLabelText('渠道名称')).toHaveValue(
    'anthropic-bearer'
  );
  expect(editDialog.queryByText('认证配置')).not.toBeInTheDocument();
  expect(editDialog.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(editDialog.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  expect(editDialog.queryByLabelText('首个密钥')).not.toBeInTheDocument();
  expect(editDialog.queryByLabelText('渠道供应商')).not.toBeInTheDocument();

  fireEvent.click(editDialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    name: 'anthropic-bearer',
    base_url: 'https://api.anthropic.com',
    protocol_base_urls: {},
    cost_discount_bp: 10000,
    status: 'active',
    remark: ''
  });
  expect(patchBodies[0]).not.toHaveProperty('provider_id');
  expect(patchBodies[0]).not.toHaveProperty('auth_config');
  expect(patchBodies[0]).not.toHaveProperty('weight');
}, 90000);

it('渠道列表「认证配置」默认 Authorization，保存 PATCH auth_config 并重新打开回显', async () => {
  const patchBodies: UpdateChannelInput[] = [];
  const channels: ChannelSummary[] = [{ ...channelWithoutKeys }];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({
          items: channels,
          total: channels.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/channels/channel-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as UpdateChannelInput;
        patchBodies.push(body);
        const updated = {
          ...channels[0],
          auth_config: body.auth_config ?? channels[0].auth_config
        };
        channels[0] = updated;
        return jsonResponse(updated);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  const channelCell = await screen.findByText('anthropic-main');
  const channelRow = channelCell.closest('tr');
  if (!channelRow) {
    throw new Error('channel row missing');
  }
  fireEvent.click(
    within(channelRow).getByRole('button', { name: '认证配置' })
  );

  const dialog = await screen.findByRole('dialog');
  const dialogScope = within(dialog);
  expect(await dialogScope.findByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(dialogScope.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  expect(dialogScope.getByText('Bearer')).toBeInTheDocument();
  expect(
    dialogScope.queryByRole('button', { name: '添加额外 Query' })
  ).not.toBeInTheDocument();
  expect(dialogScope.queryByLabelText('认证 Query 名')).not.toBeInTheDocument();

  await chooseOption('认证类型', 'API Key Header');
  fireEvent.change(dialogScope.getByLabelText('认证 Header 名'), {
    target: { value: 'x-api-key' }
  });
  fireEvent.change(dialogScope.getByLabelText('认证值前缀'), {
    target: { value: '' }
  });
  fireEvent.click(
    dialogScope.getByRole('button', { name: '添加额外 Header' })
  );
  fireEvent.change(await dialogScope.findByLabelText('额外 Header 名'), {
    target: { value: 'anthropic-version' }
  });
  fireEvent.change(dialogScope.getByLabelText('额外 Header 值'), {
    target: { value: '2023-06-01' }
  });
  fireEvent.click(dialogScope.getByRole('button', { name: /^保\s*存$/ }));

  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({ auth_config: anthropicAuth });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const refreshedRow = (await screen.findByText('anthropic-main')).closest('tr');
  if (!refreshedRow) {
    throw new Error('channel row missing after refresh');
  }
  fireEvent.click(
    within(refreshedRow).getByRole('button', { name: '认证配置' })
  );

  const reopened = within(await screen.findByRole('dialog'));
  expect(await reopened.findByLabelText('认证 Header 名')).toHaveValue(
    'x-api-key'
  );
  expect(reopened.getByLabelText('认证值前缀')).toHaveValue('');
  expect(reopened.getByLabelText('额外 Header 名')).toHaveValue(
    'anthropic-version'
  );
  expect(reopened.getByLabelText('额外 Header 值')).toHaveValue(
    '2023-06-01'
  );

  fireEvent.change(reopened.getByLabelText('认证 Header 名'), {
    target: { value: '' }
  });
  fireEvent.change(reopened.getByLabelText('认证值前缀'), {
    target: { value: '' }
  });
  await chooseOption('认证类型', 'Bearer');
  expect(reopened.getByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(reopened.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  fireEvent.click(reopened.getByRole('button', { name: '删除额外 Header' }));
  fireEvent.click(reopened.getByRole('button', { name: /^保\s*存$/ }));

  await waitFor(() => expect(patchBodies).toHaveLength(2));
  expect(patchBodies[1]).toEqual({ auth_config: bearerAuth });

  const finalRow = (await screen.findByText('anthropic-main')).closest('tr');
  if (!finalRow) {
    throw new Error('channel row missing after bearer save');
  }
  fireEvent.click(
    within(finalRow).getByRole('button', { name: '认证配置' })
  );
  const finalDialog = within(await screen.findByRole('dialog'));
  expect(await finalDialog.findByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(finalDialog.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  expect(
    finalDialog.queryByLabelText('额外 Header 名')
  ).not.toBeInTheDocument();
}, 90000);

it('渠道认证配置弹窗校验额外 Header 重名且无 Query 选项', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: [channelWithoutKeys],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  const channelRow = (await screen.findByText('anthropic-main')).closest('tr');
  if (!channelRow) {
    throw new Error('channel row missing');
  }
  fireEvent.click(
    within(channelRow).getByRole('button', { name: '认证配置' })
  );

  const dialog = within(await screen.findByRole('dialog'));
  fireEvent.mouseDown(
    dialog.getByRole('combobox', { name: '认证类型' })
  );
  await screen.findByTitle('API Key Header');
  expect(screen.queryByTitle('Query 参数')).not.toBeInTheDocument();
  fireEvent.click(screen.getByTitle('API Key Header'));

  fireEvent.change(dialog.getByLabelText('认证 Header 名'), {
    target: { value: 'x-api-key' }
  });
  fireEvent.change(dialog.getByLabelText('认证值前缀'), {
    target: { value: '' }
  });
  fireEvent.click(dialog.getByRole('button', { name: '添加额外 Header' }));
  fireEvent.click(dialog.getByRole('button', { name: '添加额外 Header' }));
  const headerNames = await dialog.findAllByLabelText('额外 Header 名');
  const headerValues = dialog.getAllByLabelText('额外 Header 值');
  fireEvent.change(headerNames[0], { target: { value: 'x-test' } });
  fireEvent.change(headerValues[0], { target: { value: '1' } });
  fireEvent.change(headerNames[1], { target: { value: 'X-TEST' } });
  fireEvent.change(headerValues[1], { target: { value: '2' } });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存$/ }));
  expect(
    await dialog.findByText(
      '额外 Header名称不能重复（不区分大小写）'
    )
  ).toBeInTheDocument();
}, 90000);

it('渠道认证配置支持 Service Account 字段并提交规范化 auth_config', async () => {
  const patchBodies: UpdateChannelInput[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({
          items: [channelWithoutKeys],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/channels/channel-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as UpdateChannelInput;
        patchBodies.push(body);
        return jsonResponse({
          ...channelWithoutKeys,
          auth_config: body.auth_config ?? channelWithoutKeys.auth_config
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  const channelRow = (await screen.findByText('anthropic-main')).closest('tr');
  if (!channelRow) {
    throw new Error('channel row missing');
  }
  fireEvent.click(
    within(channelRow).getByRole('button', { name: '认证配置' })
  );

  const dialog = within(await screen.findByRole('dialog'));
  await chooseOption('认证类型', 'Service Account (Vertex AI)');
  expect(dialog.getByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(dialog.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  const authTypeField = dialog.getByText('认证类型').closest('.ant-form-item');
  const authTypeHelp = authTypeField?.querySelector('.ant-form-item-tooltip');
  if (!authTypeHelp) {
    throw new Error('认证类型字段说明图标缺失');
  }
  fireEvent.mouseEnter(authTypeHelp);
  expect(
    await screen.findByText(/Service Account 私钥请配置在渠道密钥池中/)
  ).toBeInTheDocument();
  fireEvent.change(dialog.getByLabelText('Service Account 邮箱'), {
    target: { value: ' bot@example.iam.gserviceaccount.com ' }
  });
  fireEvent.change(dialog.getByLabelText('Token URI'), {
    target: { value: 'https://oauth2.googleapis.com/token' }
  });
  fireEvent.change(dialog.getByLabelText('Scope'), {
    target: { value: 'https://www.googleapis.com/auth/cloud-platform' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存$/ }));

  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    auth_config: {
      auth_type: 'service_account',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      extra_headers: [],
      service_account_email: 'bot@example.iam.gserviceaccount.com',
      service_account_token_uri: 'https://oauth2.googleapis.com/token',
      service_account_scope: 'https://www.googleapis.com/auth/cloud-platform'
    }
  });
}, 90000);
