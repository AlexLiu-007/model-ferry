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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-032' }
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

const ownerRow = {
  id: 'u-owner',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  status: 'active',
  disabled_reason: null,
  registered_at: '2026-12-24T01:00:00Z',
  last_login_at: '2026-12-24T02:00:00Z'
};

const memberRow = {
  id: 'u-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member',
  status: 'active',
  disabled_reason: null,
  registered_at: '2026-12-24T01:00:00Z',
  last_login_at: '2026-12-24T02:00:00Z'
};

const stubMembersFetch = (removeSucceeds = true) => {
  let removed = false;
  const deleteCalls: string[] = [];
  let memberListCalls = 0;
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-owner',
          email: 'owner@acme.test',
          display_name: 'Owner',
          role: 'owner',
          tenant_id: 'tenant-1'
        },
        tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
      });
    }
    if (url === '/api/portal/v1/wallet') {
      return jsonResponse({
        balance: 0,
        currency: 'CNY',
        updated_at: '2026-12-25T06:00:00Z'
      });
    }
    if (url.startsWith('/api/portal/v1/tenant/members?')) {
      memberListCalls += 1;
      const items = removed ? [ownerRow] : [ownerRow, memberRow];
      return jsonResponse({
        items,
        total: items.length,
        page: 1,
        page_size: 20
      });
    }
    if (
      url === '/api/portal/v1/tenant/members/u-member' &&
      method === 'DELETE'
    ) {
      deleteCalls.push(url);
      if (!removeSucceeds) {
        return jsonResponse(
          { error: { code: 'internal_error', message: '移除失败' } },
          500
        );
      }
      removed = true;
      return new Response(null, { status: 204 });
    }
    if (
      url.startsWith('/api/portal/v1/tenant/member-invites?') &&
      method === 'GET'
    ) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_portal_token', 'owner-token');
  return {
    deleteCalls,
    getMemberListCalls: () => memberListCalls
  };
};

const openRemovePopconfirm = async () => {
  const rowButton = screen.getAllByRole('button', { name: /移\s*除/ })[0];
  fireEvent.click(rowButton);
  return waitFor(() => {
    const popover = document.querySelector('.ant-popover');
    if (!popover) {
      throw new Error('popover not open');
    }
    return popover as HTMLElement;
  });
};

it('普通成员行显示移除操作，owner 行不显示', async () => {
  stubMembersFetch();
  renderPortal('/members');

  expect(await screen.findByText('member@acme.test')).toBeInTheDocument();

  const rows = screen.getAllByRole('row');
  const ownerTableRow = rows.find((row) =>
    row.textContent?.includes('owner@acme.test')
  );
  const memberTableRow = rows.find((row) =>
    row.textContent?.includes('member@acme.test')
  );
  expect(memberTableRow).toBeDefined();
  expect(ownerTableRow).toBeDefined();
  expect(
    within(memberTableRow as HTMLElement).getByRole('button', {
      name: /移\s*除/
    })
  ).toBeInTheDocument();
  expect(
    within(ownerTableRow as HTMLElement).queryByRole('button', {
      name: /移\s*除/
    })
  ).not.toBeInTheDocument();
});

it('确认移除触发 DELETE 并刷新成员列表', async () => {
  const { deleteCalls, getMemberListCalls } = stubMembersFetch();
  renderPortal('/members');

  expect(await screen.findByText('member@acme.test')).toBeInTheDocument();
  const initialListCalls = getMemberListCalls();

  const popover = await openRemovePopconfirm();
  expect(
    within(popover).getByText('确认移除成员「Member」？')
  ).toBeInTheDocument();
  expect(
    within(popover).getByText('移除后该成员将无法登录，历史数据保留。')
  ).toBeInTheDocument();
  fireEvent.click(within(popover).getByRole('button', { name: /移\s*除/ }));

  await waitFor(() => expect(deleteCalls).toEqual([
    '/api/portal/v1/tenant/members/u-member'
  ]));
  await waitFor(() =>
    expect(screen.queryByText('member@acme.test')).not.toBeInTheDocument()
  );
  expect(getMemberListCalls()).toBeGreaterThan(initialListCalls);
  expect(await screen.findByText('成员已移除')).toBeInTheDocument();
});

it('取消移除不调用 DELETE 且成员保留', async () => {
  const { deleteCalls } = stubMembersFetch();
  renderPortal('/members');

  expect(await screen.findByText('member@acme.test')).toBeInTheDocument();

  const popover = await openRemovePopconfirm();
  fireEvent.click(within(popover).getByRole('button', { name: /取\s*消/ }));

  expect(screen.getByText('member@acme.test')).toBeInTheDocument();
  expect(deleteCalls).toEqual([]);
});
