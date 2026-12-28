import { configure, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-028' }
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

const stubFetch = (user: typeof owner | typeof member) => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(user);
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
};

it('owner 菜单渲染全部 8 项且顺序为 仪表盘/请求日志/用量账单/模型广场/API Key/充值/成员管理/个人中心', async () => {
  stubFetch(owner);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/profile');

  expect(await screen.findByRole('menuitem', { name: '个人中心' })).toBeInTheDocument();
  const labels = screen
    .getAllByRole('menuitem')
    .map((item) => item.textContent?.trim());
  expect(labels).toEqual([
    '仪表盘',
    '请求日志',
    '用量账单',
    '模型广场',
    'API Key',
    '充值',
    '成员管理',
    '个人中心'
  ]);
  expect(
    document.querySelector('.ant-menu-overflow-item-rest')
  ).not.toBeInTheDocument();
});

it('member 菜单渲染全部 6 项且顺序为 仪表盘/请求日志/用量账单/模型广场/API Key/个人中心', async () => {
  stubFetch(member);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/profile');

  expect(await screen.findByRole('menuitem', { name: '个人中心' })).toBeInTheDocument();
  const labels = screen
    .getAllByRole('menuitem')
    .map((item) => item.textContent?.trim());
  expect(labels).toEqual([
    '仪表盘',
    '请求日志',
    '用量账单',
    '模型广场',
    'API Key',
    '个人中心'
  ]);
  expect(
    document.querySelector('.ant-menu-overflow-item-rest')
  ).not.toBeInTheDocument();
});
