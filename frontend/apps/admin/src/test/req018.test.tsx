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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-018' }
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

const activeTenant = {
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

const disabledTenant = {
  id: 'tenant-b',
  name: 'Beta',
  slug: 'beta',
  status: 'disabled',
  contact_email: 'ops@beta.test',
  contact_phone: null,
  remark: '',
  balance: 0,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

const disabledUsers = [
  {
    id: 'u-cascade',
    email: 'cascade@beta.test',
    display_name: 'Cascade',
    role: 'member',
    status: 'disabled',
    disabled_reason: 'tenant_disabled',
    updated_at: '2026-12-24T01:00:00Z'
  },
  {
    id: 'u-manual',
    email: 'manual@beta.test',
    display_name: 'Manual',
    role: 'owner',
    status: 'disabled',
    disabled_reason: 'manual',
    updated_at: '2026-12-24T01:00:00Z'
  }
];

const baseHandler = (
  url: string,
  method: string
): Response | null => {
  if (url === '/api/admin/v1/auth/me') {
    return jsonResponse(adminUser);
  }
  if (url === '/api/admin/v1/tenants/tree?page=1&page_size=10') {
    return jsonResponse({
      items: [
        { ...activeTenant, users: [] },
        { ...disabledTenant, users: [] }
      ],
      total: 2,
      page: 1,
      page_size: 20
    });
  }
  if (url === '/api/admin/v1/tenants?page=1&page_size=100') {
    return jsonResponse({
      items: [activeTenant, disabledTenant],
      total: 2,
      page: 1,
      page_size: 100
    });
  }
  if (url === '/api/admin/v1/tenants/tenant-b/disabled-users') {
    return jsonResponse({ items: disabledUsers });
  }
  if (url === '/api/admin/v1/tenants/tenant-b' && method === 'PATCH') {
    return jsonResponse({ ...disabledTenant, status: 'active' });
  }
  return null;
};

it('停用租户前展示连带禁用与手动禁用不受影响的固定提示', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const response = baseHandler(String(input), init?.method ?? 'GET');
      if (!response) {
        throw new Error(`unexpected fetch ${String(input)}`);
      }
      return response;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /停\s*用/ }));

  expect(
    await screen.findByText(
      '停用后将连带禁用该租户下所有启用中的成员；手动禁用的成员保持不变。'
    )
  ).toBeInTheDocument();
});

it('启用租户时默认只勾选连带禁用成员并按所选提交', async () => {
  const patchBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/tenants/tenant-b' && method === 'PATCH') {
        patchBodies.push(JSON.parse(String(init?.body)));
      }
      const response = baseHandler(url, method);
      if (!response) {
        throw new Error(`unexpected fetch ${method} ${url}`);
      }
      return response;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(await screen.findByText('Beta')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /启\s*用/ }));

  expect(
    await screen.findByText('启用租户「Beta」')
  ).toBeInTheDocument();
  const cascade = await screen.findByRole('checkbox', {
    name: /cascade@beta\.test/
  });
  const manual = screen.getByRole('checkbox', { name: /manual@beta\.test/ });
  await waitFor(() => expect(cascade).toBeChecked());
  expect(manual).not.toBeChecked();
  expect(screen.getByText('已选 1 人')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '确认启用' }));
  await waitFor(() =>
    expect(patchBodies).toEqual([
      { status: 'active', restore_user_ids: ['u-cascade'] }
    ])
  );
});

it('租户树用标签展示用户手动禁用与租户禁用连带原因', async () => {
  const users = [
    {
      id: 'u-1',
      tenant_id: 'tenant-a',
      tenant_name: 'Acme',
      email: 'active@acme.test',
      display_name: 'Active',
      role: 'member',
      registered_via: 'portal_signup',
      status: 'active',
      disabled_reason: null,
      registered_at: '2026-12-24T01:00:00Z',
      last_login_at: null,
      created_at: '2026-12-24T01:00:00Z',
      updated_at: '2026-12-24T01:00:00Z'
    },
    {
      id: 'u-2',
      tenant_id: 'tenant-a',
      tenant_name: 'Acme',
      email: 'manual@acme.test',
      display_name: 'Manual',
      role: 'member',
      registered_via: 'member_invite',
      status: 'disabled',
      disabled_reason: 'manual',
      registered_at: '2026-12-24T01:00:00Z',
      last_login_at: null,
      created_at: '2026-12-24T01:00:00Z',
      updated_at: '2026-12-24T01:00:00Z'
    },
    {
      id: 'u-3',
      tenant_id: 'tenant-a',
      tenant_name: 'Acme',
      email: 'cascade@acme.test',
      display_name: 'Cascade',
      role: 'member',
      registered_via: 'portal_signup',
      status: 'disabled',
      disabled_reason: 'tenant_disabled',
      registered_at: '2026-12-24T01:00:00Z',
      last_login_at: null,
      created_at: '2026-12-24T01:00:00Z',
      updated_at: '2026-12-24T01:00:00Z'
    }
  ];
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
          items: [{ ...activeTenant, users }],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      const response = baseHandler(url, method);
      if (!response) {
        throw new Error(`unexpected fetch ${method} ${url}`);
      }
      return response;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenants');
  expect(await screen.findByText('Active')).toBeInTheDocument();
  expect(await screen.findByText('手动禁用')).toBeInTheDocument();
  expect(screen.getByText('租户禁用连带')).toBeInTheDocument();
});
