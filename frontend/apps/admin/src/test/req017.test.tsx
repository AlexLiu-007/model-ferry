import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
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

const member = {
  id: 'user-owner',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  registered_via: 'portal_signup',
  status: 'active',
  registered_at: '2026-12-24T01:00:00Z',
  last_login_at: null,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

it('租户页无新建入口且可查看只读成员，用户页无新建编辑删除且启停仅提交 status', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url === '/api/admin/v1/tenants?page=1&page_size=20') {
      return jsonResponse({ items: [tenant], total: 1, page: 1, page_size: 20 });
    }
    if (url === '/api/admin/v1/tenants?page=1&page_size=100') {
      return jsonResponse({ items: [tenant], total: 1, page: 1, page_size: 100 });
    }
    if (url.startsWith('/api/admin/v1/users?page=1&page_size=10&tenant_id=tenant-1')) {
      return jsonResponse({ items: [member], total: 1, page: 1, page_size: 10 });
    }
    if (url.startsWith('/api/admin/v1/users?page=1&page_size=20')) {
      return jsonResponse({ items: [member], total: 1, page: 1, page_size: 20 });
    }
    if (url === '/api/admin/v1/users/user-owner' && method === 'PATCH') {
      return jsonResponse({ ...member, status: 'disabled' });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const first = renderAdmin('/tenants');
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(await screen.findByText('owner@acme.test')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /新建租户/ })).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '成员' }));
  expect(await screen.findByText('Acme · 成员（只读）')).toBeInTheDocument();
  expect((await screen.findAllByText('owner@acme.test')).length).toBeGreaterThan(0);
  expect(
    requests.some(
      (request) =>
        request.method === 'GET' &&
        request.url.startsWith('/api/admin/v1/users?') &&
        request.url.includes('tenant_id=tenant-1')
    )
  ).toBe(true);
  first.unmount();

  renderAdmin('/users');
  expect(await screen.findByText('owner@acme.test')).toBeInTheDocument();
  expect(screen.getByText('租户管理员')).toBeInTheDocument();
  expect(screen.getByText('注册时间')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /新建用户/ })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();

  const toggle = screen.getByRole('switch', {
    name: '切换 owner@acme.test 状态'
  });
  fireEvent.click(toggle);

  await waitFor(() => {
    const patch = requests.find(
      (request) =>
        request.url === '/api/admin/v1/users/user-owner' &&
        request.method === 'PATCH'
    );
    expect(patch?.body).toEqual({ status: 'disabled' });
  });
});
