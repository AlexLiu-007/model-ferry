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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-017' }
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
  created_at: '2026-12-24T01:00:00Z'
};

const tenant = {
  id: 'tenant-1',
  name: 'Acme',
  slug: 'acme',
  status: 'active',
  contact_email: null,
  contact_phone: null,
  owner_email: 'owner@acme.test',
  owner_display_name: 'Owner',
  remark: '',
  balance: 0,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

const ownerUser = {
  id: 'user-owner',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  registered_via: 'portal_signup',
  status: 'active',
  disabled_reason: null,
  registered_at: '2026-12-24T01:00:00Z',
  last_login_at: null,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

const memberUser = {
  ...ownerUser,
  id: 'user-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member'
};

it('编辑租户不再展示 RPM/TPM 配置，仅提交租户基础字段', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body =
      typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/tenants/tree?')) {
      return jsonResponse({
        items: [{ ...tenant, users: [] }],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url === '/api/admin/v1/tenants/tenant-1' && method === 'PATCH') {
      return jsonResponse({
        ...tenant,
        ...(body as Record<string, unknown>)
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(
    await screen.findByRole('heading', { name: '租户管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /编\s*辑/ }));
  expect(screen.queryByLabelText('租户 RPM 限额')).not.toBeInTheDocument();
  expect(screen.queryByLabelText('租户 TPM 限额')).not.toBeInTheDocument();
  fireEvent.change(await screen.findByLabelText('备注'), {
    target: { value: '备注更新' }
  });
  fireEvent.click(screen.getByRole('button', { name: /保存修改/ }));

  await waitFor(() => {
    const patch = requests.find(
      (request) =>
        request.url === '/api/admin/v1/tenants/tenant-1' &&
        request.method === 'PATCH'
    );
    expect(patch?.body).toEqual({ remark: '备注更新' });
  });
});

it('清空租户联系邮箱与联系电话时提交显式 null', async () => {
  const contactTenant = {
    ...tenant,
    contact_email: 'ops@acme.test',
    contact_phone: '13800000000'
  };
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body =
      typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/tenants/tree?')) {
      return jsonResponse({
        items: [{ ...contactTenant, users: [] }],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url === '/api/admin/v1/tenants/tenant-1' && method === 'PATCH') {
      return jsonResponse({
        ...contactTenant,
        ...(body as Record<string, unknown>)
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /编\s*辑/ }));
  const dialog = within(await screen.findByRole('dialog'));
  const emailInput = dialog.getByLabelText('联系邮箱');
  expect(emailInput).toHaveValue('ops@acme.test');
  fireEvent.change(emailInput, { target: { value: '' } });
  fireEvent.change(dialog.getByLabelText('联系电话'), {
    target: { value: '   ' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /保存修改/ }));

  await waitFor(() => {
    const patch = requests.find(
      (request) =>
        request.url === '/api/admin/v1/tenants/tenant-1' &&
        request.method === 'PATCH'
    );
    expect(patch?.body).toEqual({
      contact_email: null,
      contact_phone: null
    });
  });
});

it('租户管理页以树状列表合并展示租户与用户，支持搜索与用户启停', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const treeUrls: string[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body =
      typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/tenants/tree?')) {
      treeUrls.push(url);
      return jsonResponse({
        items: [{ ...tenant, users: [ownerUser, memberUser] }],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url === '/api/admin/v1/users/user-owner' && method === 'PATCH') {
      return jsonResponse({ ...ownerUser, status: 'disabled' });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const first = renderAdmin('/tenants');
  expect(
    await screen.findByRole('heading', { name: '租户管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect((await screen.findAllByText('owner@acme.test')).length).toBeGreaterThan(
    0
  );
  expect(await screen.findByText('member@acme.test')).toBeInTheDocument();
  const roleTable = screen.getByRole('table');
  expect(within(roleTable).getByText('管理员')).toBeInTheDocument();
  expect(
    within(roleTable).getByText('成员').closest('.ant-tag')
  ).toHaveClass('ant-tag-cyan');
  expect(screen.queryByRole('button', { name: /新建租户/ })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /新建用户/ })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '成员' })).not.toBeInTheDocument();

  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  expect(
    within(sidebar).getByRole('menuitem', { name: /租户管理/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: /用户管理/ })
  ).not.toBeInTheDocument();

  const tenantRow = screen.getByText('Acme').closest('tr');
  const toggle = screen.getByRole('switch', {
    name: '切换 owner@acme.test 状态'
  });
  const userRow = toggle.closest('tr');
  expect(tenantRow).toHaveClass('ant-table-row-level-0');
  expect(userRow).toHaveClass('ant-table-row-level-1');
  expect(treeUrls[0]).toBe(
    '/api/admin/v1/tenants/tree?page=1&page_size=10'
  );

  fireEvent.change(screen.getByLabelText('搜索租户或用户'), {
    target: { value: 'owner@acme.test' }
  });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() => {
    const last = treeUrls.at(-1) ?? '';
    expect(new URL(last, 'http://localhost').searchParams.get('keyword')).toBe(
      'owner@acme.test'
    );
  });

  fireEvent.click(
    await screen.findByRole('switch', { name: '切换 owner@acme.test 状态' })
  );
  await waitFor(() => {
    const patch = requests.find(
      (request) =>
        request.url === '/api/admin/v1/users/user-owner' &&
        request.method === 'PATCH'
    );
    expect(patch?.body).toEqual({ status: 'disabled' });
  });
  first.unmount();

  renderAdmin('/users');
  expect(
    await screen.findByRole('heading', { name: '租户管理' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
});
