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
import type { ChannelSummary, UpdateChannelInput } from '../api/channels';
import type { AuthConfig, ProviderSummary } from '../api/providers';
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

const openaiProvider: ProviderSummary = {
  id: 'provider-openai',
  code: 'openai',
  name: 'OpenAI',
  status: 'active',
  remark: '',
  channel_count: 0,
  auth_config: bearerAuth,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const anthropicProvider: ProviderSummary = {
  id: 'provider-anthropic',
  code: 'anthropic',
  name: 'Anthropic',
  status: 'active',
  remark: '',
  channel_count: 1,
  auth_config: anthropicAuth,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channelWithoutKeys: ChannelSummary = {
  id: 'channel-1',
  provider_id: 'provider-anthropic',
  provider_code: 'anthropic',
  provider_name: 'Anthropic',
  name: 'anthropic-main',
  base_url: 'https://api.anthropic.com',
  weight: 5,
  status: 'active',
  remark: '',
  key_count: 0,
  auth_config: noneAuth,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('供应商认证预设：无 Query 选项，默认 Bearer 预填 Authorization，Anthropic 预设提交完整 auth_config', async () => {
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/providers?') && method === 'GET') {
        return jsonResponse({
          items: [openaiProvider],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url === '/api/admin/v1/providers' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as {
          code: string;
          name: string;
          auth_config: AuthConfig;
        };
        createBodies.push(body);
        return jsonResponse(
          {
            ...openaiProvider,
            id: 'provider-created',
            code: body.code,
            name: body.name,
            auth_config: body.auth_config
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
  fireEvent.click(await screen.findByRole('tab', { name: '供应商' }));
  fireEvent.click(await screen.findByRole('button', { name: '新建供应商' }));

  expect(await screen.findByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  expect(screen.queryByLabelText('认证 Query 名')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '添加额外 Query' })
  ).not.toBeInTheDocument();

  fireEvent.mouseDown(screen.getByRole('combobox', { name: '认证类型' }));
  await screen.findByTitle('API Key Header');
  expect(screen.queryByTitle('Query 参数')).not.toBeInTheDocument();
  fireEvent.click(screen.getByTitle('API Key Header'));

  fireEvent.change(screen.getByLabelText('供应商标识'), {
    target: { value: 'anthropic' }
  });
  fireEvent.change(screen.getByLabelText('供应商名称'), {
    target: { value: 'Anthropic' }
  });

  await chooseOption('认证模板预设', 'Anthropic');

  expect(screen.getByLabelText('认证 Header 名')).toHaveValue('x-api-key');
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('');
  expect(screen.getByLabelText('额外 Header 名')).toHaveValue(
    'anthropic-version'
  );
  expect(screen.getByLabelText('额外 Header 值')).toHaveValue('2023-06-01');

  fireEvent.change(screen.getByLabelText('认证 Header 名'), {
    target: { value: '' }
  });
  await chooseOption('认证类型', '无认证');
  await chooseOption('认证类型', 'Bearer');
  expect(screen.getByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('Bearer ');

  await chooseOption('认证模板预设', 'OpenAI');
  await chooseOption('认证模板预设', 'Anthropic');
  fireEvent.change(screen.getByLabelText('认证 Header 名'), {
    target: { value: '' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await screen.findByText('请输入认证 Header 名')
  ).toBeInTheDocument();
  expect(createBodies).toHaveLength(0);

  fireEvent.change(screen.getByLabelText('认证 Header 名'), {
    target: { value: 'x-api-key' }
  });
  await waitFor(() =>
    expect(
      screen.queryByText('请输入认证 Header 名')
    ).not.toBeInTheDocument()
  );
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toMatchObject({
    code: 'anthropic',
    name: 'Anthropic',
    auth_config: anthropicAuth
  });
}, 60000);

it('渠道新增/编辑弹窗无认证配置，新建提交不含 auth_config 并携带首个密钥', async () => {
  const createBodies: unknown[] = [];
  const channels: ChannelSummary[] = [{ ...channelWithoutKeys }];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/providers?') && method === 'GET') {
        return jsonResponse({
          items: [anthropicProvider],
          total: 1,
          page: 1,
          page_size: 100
        });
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
          provider_id: string;
          name: string;
          base_url: string;
          initial_secret?: string;
        };
        createBodies.push(body);
        const created: ChannelSummary = {
          ...channelWithoutKeys,
          id: 'channel-created',
          name: body.name,
          base_url: body.base_url,
          key_count: body.initial_secret ? 1 : 0
        };
        channels.unshift(created);
        return jsonResponse(created, 201);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(await screen.findByText('anthropic-main')).toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: '配置密钥' })
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));
  expect(await screen.findByLabelText('渠道名称')).toBeInTheDocument();
  expect(screen.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('额外 Header 名')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '重置为供应商默认' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '添加额外 Query' })
  ).not.toBeInTheDocument();
  expect(
    screen.getByText(
      '请填写到 /v1 结束的上游地址，例如 https://api.openai.com/v1'
    )
  ).toBeInTheDocument();
  expect(screen.getByLabelText('Base URL')).toHaveAttribute(
    'placeholder',
    'https://api.openai.com/v1'
  );

  fireEvent.change(screen.getByLabelText('渠道名称'), {
    target: { value: 'anthropic-bearer' }
  });
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'https://api.anthropic.com' }
  });
  await chooseOption('渠道供应商', 'Anthropic（anthropic）');
  fireEvent.change(screen.getByLabelText('首个密钥'), {
    target: { value: 'sk-initial-12345678' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    provider_id: 'provider-anthropic',
    name: 'anthropic-bearer',
    base_url: 'https://api.anthropic.com',
    weight: 1,
    status: 'active',
    remark: '',
    initial_secret: 'sk-initial-12345678'
  });

  const createdCell = await screen.findByText('anthropic-bearer');
  const createdRow = createdCell.closest('tr');
  if (!createdRow) {
    throw new Error('created channel row missing');
  }
  await waitFor(() =>
    expect(
      within(createdRow).getByRole('button', { name: '密钥池' })
    ).toBeInTheDocument()
  );
  expect(
    document.body.textContent?.includes('sk-initial-12345678')
  ).toBe(false);

  fireEvent.click(within(createdRow).getByRole('button', { name: '编辑' }));
  expect(await screen.findByLabelText('渠道名称')).toHaveValue(
    'anthropic-bearer'
  );
  expect(screen.queryByLabelText('首个密钥')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '重置为供应商默认' })
  ).not.toBeInTheDocument();
}, 60000);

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
      if (url.startsWith('/api/admin/v1/providers?') && method === 'GET') {
        return jsonResponse({
          items: [anthropicProvider],
          total: 1,
          page: 1,
          page_size: 100
        });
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
}, 60000);

it('渠道认证配置弹窗校验额外 Header 重名且无 Query 选项', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [anthropicProvider],
          total: 1,
          page: 1,
          page_size: 100
        });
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
}, 60000);
