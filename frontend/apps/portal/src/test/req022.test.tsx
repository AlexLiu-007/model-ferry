import { configure, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-022' }
  });

const renderPortal = (initialEntry: string) =>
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

const owner = {
  id: 'u-owner',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  tenant_id: 'tenant-1'
};

const member = {
  id: 'u-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member',
  tenant_id: 'tenant-1'
};

const meResponse = (user: typeof owner | typeof member): Response =>
  jsonResponse({
    user,
    tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
  });

it('成员导航不显示充值，仅保留仪表盘/API Key/个人中心', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return jsonResponse({
          balance: 0,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/profile');
  expect(await screen.findByRole('menuitem', { name: '个人中心' })).toBeInTheDocument();
  expect(screen.getByRole('menuitem', { name: '仪表盘' })).toBeInTheDocument();
  expect(screen.getByRole('menuitem', { name: '模型广场' })).toBeInTheDocument();
  expect(screen.getByRole('menuitem', { name: 'API Key' })).toBeInTheDocument();
  expect(screen.queryByRole('menuitem', { name: '充值' })).not.toBeInTheDocument();
  expect(screen.queryByRole('menuitem', { name: '成员管理' })).not.toBeInTheDocument();
});

it('成员直达 /recharge 显示无权限且不请求充值订单', async () => {
  const requests: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      requests.push(url);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return jsonResponse({
          balance: 0,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/recharge');
  expect(await screen.findByText('无权限')).toBeInTheDocument();
  expect(screen.getByText('仅租户管理员可访问充值页面')).toBeInTheDocument();
  expect(screen.queryByLabelText('充值金额')).not.toBeInTheDocument();
  expect(screen.queryByText('申请充值')).not.toBeInTheDocument();
  expect(requests.some((url) => url.includes('/recharge-orders'))).toBe(false);
});

it('owner 导航显示充值并可正常进入充值页加载订单列表', async () => {
  const requests: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      requests.push(url);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(owner);
      }
      if (url === '/api/portal/v1/wallet') {
        return jsonResponse({
          balance: 0,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      if (url.startsWith('/api/portal/v1/recharge-orders?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/recharge');
  expect(await screen.findByRole('menuitem', { name: '充值' })).toBeInTheDocument();
  expect(screen.getByRole('menuitem', { name: '成员管理' })).toBeInTheDocument();
  expect(screen.getByRole('menuitem', { name: '模型广场' })).toBeInTheDocument();
  expect(await screen.findByRole('heading', { name: '充值' })).toBeInTheDocument();
  expect(await screen.findByLabelText('充值金额')).toBeInTheDocument();
  expect(
    requests.some((url) => url.startsWith('/api/portal/v1/recharge-orders?'))
  ).toBe(true);
});
