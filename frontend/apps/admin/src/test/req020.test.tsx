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
import type { ChannelSummary } from '../api/channels';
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
  fireEvent.click(await screen.findByTitle(optionTitle));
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
  auth_query_name: null,
  extra_headers: [],
  extra_query: []
};

const anthropicAuth: AuthConfig = {
  auth_type: 'api_key_header',
  auth_header_name: 'x-api-key',
  auth_value_prefix: '',
  auth_query_name: null,
  extra_headers: [{ name: 'anthropic-version', value: '2023-06-01' }],
  extra_query: []
};

const openaiProvider: ProviderSummary = {
  id: 'provider-openai',
  code: 'openai',
  name: 'OpenAI',
  status: 'active',
  remark: '',
  channel_count: 0,
  auth_config: noneAuth,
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

it('供应商选择 Anthropic 预设填充 x-api-key 与 anthropic-version，校验必填 Header 并提交完整 auth_config', async () => {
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

  fireEvent.change(await screen.findByLabelText('供应商标识'), {
    target: { value: 'anthropic' }
  });
  fireEvent.change(screen.getByLabelText('供应商名称'), {
    target: { value: 'Anthropic' }
  });

  await chooseOption('认证模板预设', 'Anthropic');

  expect(screen.getByText('API Key Header')).toBeInTheDocument();
  expect(screen.getByLabelText('认证 Header 名')).toHaveValue('x-api-key');
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('');
  expect(screen.getByLabelText('额外 Header 名')).toHaveValue(
    'anthropic-version'
  );
  expect(screen.getByLabelText('额外 Header 值')).toHaveValue('2023-06-01');

  await chooseOption('认证模板预设', 'OpenAI');
  expect(screen.getByText('Bearer')).toBeInTheDocument();
  expect(screen.getByLabelText('认证 Header 名')).toHaveValue(
    'Authorization'
  );
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('Bearer ');
  expect(screen.queryByLabelText('额外 Header 名')).not.toBeInTheDocument();

  await chooseOption('认证模板预设', 'Anthropic');
  expect(screen.getByLabelText('认证 Header 名')).toHaveValue('x-api-key');
  expect(screen.getByLabelText('额外 Header 名')).toHaveValue(
    'anthropic-version'
  );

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

it('新建渠道选择供应商预填认证配置，「重置为供应商默认」可恢复预填值', async () => {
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
  expect(await screen.findByText('anthropic-main')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));

  await chooseOption('渠道供应商', 'Anthropic（anthropic）');
  expect(screen.getByLabelText('认证 Header 名')).toHaveValue('x-api-key');
  expect(screen.getByLabelText('认证值前缀')).toHaveValue('');
  expect(screen.getByLabelText('额外 Header 名')).toHaveValue(
    'anthropic-version'
  );
  expect(screen.getByLabelText('额外 Header 值')).toHaveValue('2023-06-01');

  await chooseOption('认证类型', 'Query 参数');
  expect(screen.getByLabelText('认证 Query 名')).toHaveValue('');
  expect(screen.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '重置为供应商默认' }));
  expect(await screen.findByLabelText('认证 Header 名')).toHaveValue(
    'x-api-key'
  );
  expect(screen.queryByLabelText('认证 Query 名')).not.toBeInTheDocument();
}, 60000);

it('渠道覆盖为 Bearer 并带首个密钥提交，列表无明文且 key_count=1 后显示密钥池', async () => {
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
          auth_config: AuthConfig;
          initial_secret?: string;
        };
        createBodies.push(body);
        const created: ChannelSummary = {
          ...channelWithoutKeys,
          id: 'channel-created',
          name: body.name,
          base_url: body.base_url,
          key_count: body.initial_secret ? 1 : 0,
          auth_config: body.auth_config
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
  fireEvent.change(await screen.findByLabelText('渠道名称'), {
    target: { value: 'anthropic-bearer' }
  });
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'https://api.anthropic.com' }
  });
  await chooseOption('渠道供应商', 'Anthropic（anthropic）');
  await chooseOption('认证类型', 'Bearer');
  fireEvent.change(screen.getByLabelText('认证 Header 名'), {
    target: { value: 'Authorization' }
  });
  fireEvent.change(screen.getByLabelText('认证值前缀'), {
    target: { value: 'Bearer ' }
  });
  fireEvent.click(screen.getByRole('button', { name: '删除额外 Header' }));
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
    auth_config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      auth_query_name: null,
      extra_headers: [],
      extra_query: []
    },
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
}, 60000);

it('渠道 Query 认证校验必填 Query 名与额外 Header 重名', async () => {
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
  expect(await screen.findByText('anthropic-main')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));
  fireEvent.change(await screen.findByLabelText('渠道名称'), {
    target: { value: 'anthropic-query' }
  });
  expect(
    screen.getByText(
      '请填写到 /v1 结束的上游地址，例如 https://api.openai.com/v1'
    )
  ).toBeInTheDocument();
  expect(screen.getByLabelText('Base URL')).toHaveAttribute(
    'placeholder',
    'https://api.openai.com/v1'
  );
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'https://api.anthropic.com' }
  });
  await chooseOption('渠道供应商', 'Anthropic（anthropic）');
  await chooseOption('认证类型', 'Query 参数');

  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await screen.findByText('请输入认证 Query 名')
  ).toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('认证 Query 名'), {
    target: { value: 'key' }
  });
  fireEvent.click(screen.getByRole('button', { name: '添加额外 Header' }));
  const headerNames = await screen.findAllByLabelText('额外 Header 名');
  const headerValues = screen.getAllByLabelText('额外 Header 值');
  fireEvent.change(headerNames[1], {
    target: { value: 'ANTHROPIC-VERSION' }
  });
  fireEvent.change(headerValues[1], { target: { value: '2024-01-01' } });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await screen.findByText('额外 Header名称不能重复（不区分大小写）')
  ).toBeInTheDocument();
}, 60000);
