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
import type { ChannelKeySummary, ChannelSummary } from '../api/channels';
import type { ProviderSummary } from '../api/providers';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-009' }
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

const provider: ProviderSummary = {
  id: 'provider-1',
  code: 'openai',
  name: 'OpenAI',
  status: 'active',
  remark: '',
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

const baseKey: ChannelKeySummary = {
  id: 'key-1',
  channel_id: 'channel-1',
  label: 'primary-1',
  secret_last4: '1234',
  weight: 10,
  status: 'active',
  expires_at: null,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('渠道与供应商表单拦截越界权重、非法 base_url 与非法 code', async () => {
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
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [provider],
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
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('openai-main')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建渠道' }));
  fireEvent.change(await screen.findByLabelText('渠道名称'), {
    target: { value: 'openai-backup' }
  });
  fireEvent.change(screen.getByLabelText('Base URL'), {
    target: { value: 'ftp://invalid.example.com' }
  });
  fireEvent.change(screen.getByLabelText('渠道成本折扣'), {
    target: { value: '11' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(
    await screen.findByText('请输入 http:// 或 https:// 开头的地址')
  ).toBeInTheDocument();
  expect(
    await screen.findByText('成本折扣需在 0.0001 到 10.0 之间')
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /^取\s*消$/ }));

  fireEvent.click(
    within(screen.getByRole('menu', { name: '管理端导航' })).getByRole('menuitem', {
      name: /供应商/
    })
  );
  expect(
    await screen.findByRole('heading', { name: '供应商' })
  ).toBeInTheDocument();
  fireEvent.click(await screen.findByRole('button', { name: '新建供应商' }));
  fireEvent.change(await screen.findByLabelText('供应商标识'), {
    target: { value: 'Bad_Code' }
  });
  fireEvent.change(screen.getByLabelText('供应商名称'), {
    target: { value: 'Invalid' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(
    await screen.findByText(
      '仅支持 2-32 位小写字母、数字或短横线，且以字母或数字开头'
    )
  ).toBeInTheDocument();
}, 60000);

it('密钥池只展示末 4 位、创建提交 secret 且连通性测试展示真实结果', async () => {
  const keys: (ChannelKeySummary & { secret?: string })[] = [
    { ...baseKey, secret: 'sk-hidden-on-list-should-not-render' }
  ];
  const createBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [provider],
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
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/channels/channel-1/keys?') &&
        method === 'GET'
      ) {
        return jsonResponse({
          items: keys,
          total: keys.length,
          page: 1,
          page_size: 10
        });
      }
      if (
        url === '/api/admin/v1/channels/channel-1/keys' &&
        method === 'POST'
      ) {
        const body = JSON.parse(String(init?.body)) as {
          label: string;
          secret: string;
          weight: number;
          status: 'active' | 'disabled';
        };
        createBodies.push(body);
        keys.push({
          ...baseKey,
          id: 'key-2',
          label: body.label,
          secret_last4: body.secret.slice(-4),
          weight: body.weight,
          status: body.status
        });
        return jsonResponse(
          {
            ...baseKey,
            id: 'key-2',
            label: body.label,
            secret_last4: body.secret.slice(-4),
            weight: body.weight,
            status: body.status
          },
          201
        );
      }
      if (
        url === '/api/admin/v1/channels/channel-1/test' &&
        method === 'POST'
      ) {
        return jsonResponse({
          channel_id: 'channel-1',
          status: 'auth_failed',
          http_status: 401,
          latency_ms: 321,
          message: '上游返回 401 Unauthorized'
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(await screen.findByText('openai-main')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '密钥池' }));
  expect(await screen.findByText('primary-1')).toBeInTheDocument();
  expect(screen.getByText('••••1234')).toBeInTheDocument();
  expect(
    screen.queryByText('sk-hidden-on-list-should-not-render')
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建密钥' }));
  fireEvent.change(await screen.findByLabelText('密钥标签'), {
    target: { value: 'backup-2' }
  });
  fireEvent.change(screen.getByLabelText('密钥'), {
    target: { value: 'sk-new-secret-9999' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    label: 'backup-2',
    secret: 'sk-new-secret-9999',
    weight: 1,
    status: 'active'
  });
  expect(await screen.findByText('••••9999')).toBeInTheDocument();
  expect(screen.queryByText('sk-new-secret-9999')).not.toBeInTheDocument();

  const drawerClose = document.querySelector<HTMLButtonElement>(
    '.ant-drawer-close'
  );
  if (!drawerClose) {
    throw new Error('drawer close button missing');
  }
  fireEvent.click(drawerClose);
  const testButton = await screen.findByRole('button', {
    name: '连通性测试'
  });
  fireEvent.click(testButton);
  expect(
    await screen.findByText('连通性测试 · openai-main')
  ).toBeInTheDocument();
  expect(screen.getByText('认证失败')).toBeInTheDocument();
  expect(screen.getByText('401')).toBeInTheDocument();
  expect(screen.getByText('321 ms')).toBeInTheDocument();
  expect(screen.getByText('上游返回 401 Unauthorized')).toBeInTheDocument();
  expect(
    screen.queryByText(/连通性测试占位/)
  ).not.toBeInTheDocument();
}, 60000);
