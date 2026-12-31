import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
} from '@testing-library/react';
import type { ReactNode } from 'react';
import { App as AntdApp } from 'antd';
import { QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { AdminUser } from '../api/auth';
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { ProviderSummary } from '../api/providers';
import type { TenantRecord } from '../api/tenants';
import { AuthContext, type AuthContextValue } from '../auth/AuthContext';
import { getPermissionsForUser } from '../app/permissions';
import { createAppQueryClient } from '../app/providers';
import { ProvidersTab } from '../features/channels/ProvidersTab';
import { LoginPage } from '../pages/LoginPage';
import { TenantKeysDrawer } from '../features/tenants/TenantKeysDrawer';
import { BillingItemsTab } from '../features/billing/BillingItemsTab';
import { TenantDiscountsTab } from '../features/models/TenantDiscountsTab';
import { WalletsPage } from '../features/wallets/WalletsPage';
import { RechargesPage } from '../features/recharges/RechargesPage';
import { RouteTargetsPage } from '../features/route-targets/RouteTargetsPage';
import { ReportTab } from '../features/usage/ReportTab';
import { AdminLayout } from '../layouts/AdminLayout';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json',
      'x-request-id': 'regression-test'
    }
  });

const makeUser = (permissions: string[]): AdminUser => ({
  id: 'u-1',
  username: 'tester',
  email: 'tester@example.com',
  display_name: '测试账号',
  role: 'custom',
  status: 'active',
  permissions,
  created_at: '2026-12-25T01:00:00Z'
});

const renderWithAuth = (ui: ReactNode, permissions: string[]) => {
  const user = makeUser(permissions);
  const auth: AuthContextValue = {
    user,
    initializing: false,
    login: async () => undefined,
    logout: async () => undefined
  };
  return render(
    <AntdApp>
      <QueryClientProvider client={createAppQueryClient()}>
        <AuthContext.Provider value={auth}>
          <MemoryRouter
            future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
          >
            {ui}
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>
    </AntdApp>
  );
};

const LocationProbe = ({ name }: { name: string }) => {
  const location = useLocation();
  return (
    <div>
      {name}:{location.pathname}
      {location.search}
    </div>
  );
};

const tenant: TenantRecord = {
  id: 'tenant-1',
  name: 'Acme',
  slug: 'acme',
  status: 'active',
  contact_email: null,
  contact_phone: null,
  remark: '',
  balance: 1_000_000,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-1',
  name: 'openai-main',
  base_url: 'https://api.openai.com/v1',
  protocol_base_urls: {},
  weight: 1,
  status: 'active',
  remark: '',
  key_count: 1,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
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
  supports_tools: true,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'high'],
  entry_protocols: ['openai_chat'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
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

it('空权限数组不回退角色矩阵，未提供 permissions 时才回退', () => {
  expect(
    getPermissionsForUser({ role: 'admin', permissions: [] }).size
  ).toBe(0);
  expect(
    getPermissionsForUser({ role: 'admin' }).has('tenant:manage')
  ).toBe(true);
  expect(
    getPermissionsForUser({ role: 'finance', permissions: [] }).has(
      'wallet:adjust'
    )
  ).toBe(false);
});

it('无 tenant_key:manage 时密钥抽屉只展示状态标签且不渲染开关', async () => {
  const patchCalls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/tenants/tenant-1/keys?')) {
        if (method === 'PATCH') {
          patchCalls.push(url);
        }
        return jsonResponse({
          items: [
            {
              id: 'key-1',
              name: 'primary-key',
              key_prefix: 'sk-mf-1',
              status: 'active',
              created_by: 'u-1',
              created_by_name: '测试账号',
              assigned_user_id: null,
              assigned_user_name: null,
              last_used_at: null,
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  renderWithAuth(
    <TenantKeysDrawer tenant={tenant} onClose={() => undefined} />,
    ['tenant_key:read']
  );
  expect(await screen.findByText('primary-key')).toBeInTheDocument();
  expect(screen.getByText('启用')).toBeInTheDocument();
  expect(screen.queryByRole('switch')).not.toBeInTheDocument();
  expect(patchCalls).toHaveLength(0);
});

it('供应商只读角色隐藏新建/编辑/删除', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [provider],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  renderWithAuth(<ProvidersTab />, ['provider:read']);
  expect(await screen.findByText('OpenAI')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建供应商' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '编辑' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '删除' })
  ).not.toBeInTheDocument();
});

it('计量项与租户折扣只读角色隐藏写操作按钮', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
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
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const billingView = renderWithAuth(<BillingItemsTab />, [
    'billing_item:read'
  ]);
  expect(await screen.findByText('text_input')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建计量项' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '编辑' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '删除' })
  ).not.toBeInTheDocument();
  expect(screen.getByRole('button', { name: '映射' })).toBeInTheDocument();
  billingView.unmount();

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/tenant-discounts?')) {
        return jsonResponse({
          items: [
            {
              batch_id: 'batch-1',
              tenant_id: 'tenant-1',
              tenant_name: 'Acme',
              models: [
                { id: 'm-1', alias_id: 'alias-1', model_name: 'gpt-4o' }
              ],
              channel_id: null,
              channel_name: null,
              channel_key_id: null,
              channel_key_label: null,
              discount_bp: 9000,
              status: 'active',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  renderWithAuth(<TenantDiscountsTab />, ['tenant_discount:read']);
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建租户折扣' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '编辑' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '删除' })
  ).not.toBeInTheDocument();
});

it('钱包无 wallet:adjust 隐藏调账，充值无 recharge:review 隐藏通过驳回', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse({
          items: [tenant],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/wallets?')) {
        return jsonResponse({
          items: [
            {
              id: 'wallet-1',
              tenant_id: 'tenant-1',
              tenant_name: 'Acme',
              balance: 1_000_000,
              frozen: 0,
              credit_limit: 0,
              currency: 'CNY',
              version: 1,
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const wallets = renderWithAuth(<WalletsPage />, ['wallet:read']);
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '调账' })
  ).not.toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: '查看账本' })
  ).toBeInTheDocument();
  wallets.unmount();

  const order = {
    id: 'order-1',
    tenant_id: 'tenant-1',
    tenant_name: 'Acme',
    amount: 1_000_000,
    currency: 'CNY',
    transfer_ref: 'TR-1',
    remark: '',
    status: 'pending',
    submitted_by: 'u-1',
    submitted_by_email: 'owner@acme.test',
    reviewed_by: null,
    reviewed_at: null,
    review_remark: null,
    created_at: '2026-12-25T01:00:00Z'
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse({
          items: [tenant],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/recharge-orders/order-1') {
        return jsonResponse({ order, attachments: [] });
      }
      if (url.startsWith('/api/admin/v1/recharge-orders?')) {
        return jsonResponse({
          items: [order],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  renderWithAuth(<RechargesPage />, ['recharge:read']);
  expect(await screen.findByText('TR-1')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '查看详情' }));
  expect(await screen.findByText('充值订单详情')).toBeInTheDocument();
  await screen.findByText('order-1');
  expect(
    screen.queryByRole('button', { name: /^通\s*过$/ })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /^驳\s*回$/ })
  ).not.toBeInTheDocument();
});

it('模型路由只读角色隐藏新建、编辑与删除', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 100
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
              channel_id: 'channel-1',
              channel_name: 'openai-main',
              channel_base_url: 'https://api.openai.com/v1',
              upstream_model: 'gpt-4o',
              protocols: ['openai_chat'],
              priority: 100,
              weight: 1,
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  renderWithAuth(<RouteTargetsPage />, ['route_target:read']);
  expect(await screen.findByText('openai-main')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '新建模型路由' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '编辑' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: '删除' })
  ).not.toBeInTheDocument();
});

it('报表页无 usage:financial 隐藏财务列，导出 CSV 携带筛选并触发下载', async () => {
  const exportUrls: string[] = [];
  const usageModelUrls: string[] = [];
  const downloadNames: string[] = [];
  const createObjectUrl = vi.fn(() => 'blob:mock-report');
  const revokeObjectUrl = vi.fn();
  const originalCreate = URL.createObjectURL;
  const originalRevoke = URL.revokeObjectURL;
  URL.createObjectURL = createObjectUrl;
  URL.revokeObjectURL = revokeObjectUrl;
  const clickSpy = vi
    .spyOn(HTMLAnchorElement.prototype, 'click')
    .mockImplementation(function (this: HTMLAnchorElement) {
      downloadNames.push(this.download);
    });
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse({
          items: [tenant],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/usage/models') {
        usageModelUrls.push(url);
        return jsonResponse({ items: ['gpt-4o', 'historical-model'] });
      }
      if (url.startsWith('/api/admin/v1/usage/report/export')) {
        exportUrls.push(url);
        return new Response('a,b\n1,2\n', {
          status: 200,
          headers: {
            'Content-Type': 'text/csv',
            'Content-Disposition': 'attachment; filename="usage-report-custom.csv"'
          }
        });
      }
      if (url.startsWith('/api/admin/v1/usage/report?')) {
        return jsonResponse({
          items: [
            {
              tenant_id: 'tenant-1',
              tenant_name: 'Acme',
              requests: 1,
              prompt_tokens: 10,
              completion_tokens: 5,
              total_tokens: 15,
              cost_micro: 2_500_000,
              upstream_cost_micro: 1_000_000,
              profit_micro: 1_500_000
            }
          ],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  renderWithAuth(<ReportTab />, ['billing_report:read', 'usage:read']);
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  await waitFor(() => expect(usageModelUrls).toHaveLength(1));
  expect(
    screen.queryByRole('columnheader', { name: /成本/ })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: /毛利/ })
  ).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /导出 CSV/ }));
  await waitFor(() => expect(exportUrls).toHaveLength(1));
  expect(exportUrls[0]).toContain('/api/admin/v1/usage/report/export?');
  expect(exportUrls[0]).toContain('group_by=tenant');
  await waitFor(() => expect(downloadNames).toEqual(['usage-report-custom.csv']));
  expect(createObjectUrl).toHaveBeenCalled();
  expect(revokeObjectUrl).toHaveBeenCalledWith('blob:mock-report');
  clickSpy.mockRestore();
  URL.createObjectURL = originalCreate;
  URL.revokeObjectURL = originalRevoke;
});

it('深链登录后回到站内相对路径，非法目标回退首页', async () => {
  const login = vi.fn(async () => undefined);
  const auth: AuthContextValue = {
    user: null,
    initializing: false,
    login,
    logout: async () => undefined
  };
  const renderLogin = (from: string) =>
    render(
      <AntdApp>
        <AuthContext.Provider value={auth}>
          <MemoryRouter
            initialEntries={[{ pathname: '/login', state: { from } }]}
            future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
          >
            <Routes>
              <Route path="/login" element={<LoginPage />} />
              <Route path="/wallets" element={<LocationProbe name="wallets" />} />
              <Route path="/" element={<LocationProbe name="home" />} />
            </Routes>
          </MemoryRouter>
        </AuthContext.Provider>
      </AntdApp>
    );

  const valid = renderLogin('/wallets?currency=CNY');
  fireEvent.change(screen.getByLabelText('账号'), {
    target: { value: 'admin' }
  });
  fireEvent.change(screen.getByLabelText('密码'), {
    target: { value: 'Secret#2026' }
  });
  fireEvent.click(screen.getByRole('button', { name: /登\s*录/ }));
  expect(
    await screen.findByText('wallets:/wallets?currency=CNY')
  ).toBeInTheDocument();
  expect(login).toHaveBeenCalledWith('admin', 'Secret#2026');
  valid.unmount();

  login.mockClear();
  renderLogin('//evil.example.com/path');
  fireEvent.change(screen.getByLabelText('账号'), {
    target: { value: 'admin' }
  });
  fireEvent.change(screen.getByLabelText('密码'), {
    target: { value: 'Secret#2026' }
  });
  fireEvent.click(screen.getByRole('button', { name: /登\s*录/ }));
  expect(await screen.findByText('home:/')).toBeInTheDocument();
});

it('通知 Popover 展示待审核充值数量并可跳转充值审核', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/recharge-orders')) {
        return jsonResponse({ items: [], total: 2, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const user = makeUser(['recharge:read']);
  const auth: AuthContextValue = {
    user,
    initializing: false,
    login: async () => undefined,
    logout: async () => undefined
  };
  render(
    <AntdApp>
      <QueryClientProvider client={createAppQueryClient()}>
        <AuthContext.Provider value={auth}>
          <MemoryRouter
            initialEntries={['/']}
            future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
          >
            <Routes>
              <Route element={<AdminLayout />}>
                <Route path="/" element={<div>dashboard-root</div>} />
                <Route path="/recharges" element={<div>recharges-page</div>} />
              </Route>
            </Routes>
          </MemoryRouter>
        </AuthContext.Provider>
      </QueryClientProvider>
    </AntdApp>
  );
  expect(await screen.findByText('dashboard-root')).toBeInTheDocument();
  await waitFor(() =>
    expect(
      screen.getByRole('button', { name: '通知' })
    ).toBeInTheDocument()
  );
  fireEvent.click(screen.getByRole('button', { name: '通知' }));
  expect(
    await screen.findByText('待审核充值 2 笔')
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '前往审核' }));
  expect(await screen.findByText('recharges-page')).toBeInTheDocument();
});
