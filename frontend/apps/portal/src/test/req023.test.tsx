import {
  configure,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import { focusManager } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

afterEach(() => {
  focusManager.setFocused(undefined);
});

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-023' }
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

it('owner 与 member 登录后顶栏与个人中心均展示 ¥123.45', async () => {
  let currentUser = owner;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(currentUser);
      }
      if (url === '/api/portal/v1/wallet') {
        return jsonResponse({
          balance: 123_450_000,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  const first = renderPortal('/profile');
  expect(await screen.findByText('钱包余额')).toBeInTheDocument();
  await waitFor(() => expect(screen.getAllByText('¥123.45')).toHaveLength(2));
  first.unmount();

  currentUser = member;
  window.localStorage.setItem('mf_portal_token', 'member-token');
  renderPortal('/profile');
  expect(await screen.findByText('钱包余额')).toBeInTheDocument();
  await waitFor(() => expect(screen.getAllByText('¥123.45')).toHaveLength(2));
  expect(screen.getByRole('menuitem', { name: '个人中心' })).toBeInTheDocument();
});

it('零余额显示 ¥0.00 且个人中心展示格式化后的更新时间', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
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
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/profile');
  expect(await screen.findByText('钱包余额')).toBeInTheDocument();
  await waitFor(() => expect(screen.getAllByText('¥0.00')).toHaveLength(2));
  expect(screen.getByText('2026-12-25 14:00:00')).toBeInTheDocument();
});

it('窗口重新聚焦时重新请求钱包并更新顶栏与个人中心余额', async () => {
  const walletRequests: string[] = [];
  let balance = 123_450_000;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        walletRequests.push(url);
        return jsonResponse({
          balance,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/profile');
  expect(await screen.findByText('钱包余额')).toBeInTheDocument();
  await waitFor(() => expect(screen.getAllByText('¥123.45')).toHaveLength(2));
  expect(walletRequests).toHaveLength(1);

  balance = 678_900_000;
  focusManager.setFocused(false);
  focusManager.setFocused(true);

  await waitFor(() => expect(screen.getAllByText('¥678.90')).toHaveLength(2));
  expect(walletRequests).toHaveLength(2);
});

it('钱包接口 500 时顶栏与个人中心降级为 — 且共享查询只请求一次', async () => {
  const walletRequests: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        walletRequests.push(url);
        return jsonResponse(
          { error: { code: 'internal_error', message: '钱包服务异常' } },
          500
        );
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  try {
    renderPortal('/profile');
    expect(await screen.findByText('钱包余额')).toBeInTheDocument();
    await waitFor(() => expect(walletRequests).toHaveLength(1));
    await new Promise((resolve) => setTimeout(resolve, 20));

    const headerBalance = document.querySelector('.portal-wallet-balance');
    expect(headerBalance).not.toBeNull();
    expect(headerBalance?.textContent).toContain('—');

    const walletCard = screen.getByText('钱包余额').closest('.ant-card');
    expect(walletCard).not.toBeNull();
    expect(within(walletCard as HTMLElement).getAllByText('—')).toHaveLength(2);
    expect(
      screen.getByRole('heading', { name: '个人中心' })
    ).toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
});
