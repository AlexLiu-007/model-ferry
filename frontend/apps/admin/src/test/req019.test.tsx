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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-019' }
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
  id: 'tenant-a',
  name: 'Acme',
  slug: 'acme',
  status: 'active',
  contact_email: 'ops@acme.test',
  contact_phone: null,
  remark: '',
  balance: 0,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

const keyRecord = {
  id: 'key-1',
  name: 'prod-gateway',
  key_prefix: 'sk-mf-AbCdEf',
  status: 'active',
  created_by: 'u-owner',
  created_by_name: 'Owner',
  assigned_user_id: null,
  assigned_user_name: null,
  last_used_at: null,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('admin 租户 Key 抽屉只读展示并仅通过 PATCH 启停', async () => {
  const patches: { url: string; body?: unknown }[] = [];
  let disabled = false;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/tenants/tree?page=1&page_size=10') {
        return jsonResponse({
          items: [{ ...tenant, users: [] }],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/tenants/tenant-a/keys?') &&
        method === 'GET'
      ) {
        return jsonResponse({
          items: [{ ...keyRecord, status: disabled ? 'disabled' : 'active' }],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      if (
        url === '/api/admin/v1/tenants/tenant-a/keys/key-1' &&
        method === 'PATCH'
      ) {
        const body =
          typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
        patches.push({ url, body });
        disabled = true;
        return jsonResponse({ ...keyRecord, status: 'disabled' });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(await screen.findByText('Acme')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: 'API Key' }));
  expect(await screen.findByText('prod-gateway')).toBeInTheDocument();
  const drawer = within(screen.getByRole('dialog'));
  expect(drawer.getByText('sk-mf-AbCdEf')).toBeInTheDocument();
  expect(drawer.getByText('启用')).toBeInTheDocument();
  expect(
    drawer.queryByRole('button', { name: /创建|删除|分配/ })
  ).not.toBeInTheDocument();

  const toggle = drawer.getByRole('switch');
  expect(toggle).toBeChecked();
  fireEvent.click(toggle);

  await waitFor(() => expect(patches).toHaveLength(1));
  expect(patches[0].body).toEqual({ status: 'disabled' });
  expect(await drawer.findByText('停用')).toBeInTheDocument();
  expect(toggle).not.toBeChecked();
}, 60000);
