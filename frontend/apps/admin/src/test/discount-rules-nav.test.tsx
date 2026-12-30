import {
  configure,
  fireEvent,
  render,
  screen,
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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'discount-rules' }
  });

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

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

it('定价与限流菜单包含租户折扣、汇率设置、时段规则与租户限流并路由到独立页面', async () => {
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
      if (url.startsWith('/api/admin/v1/tenant-discounts?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/tenant-rate-limits?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/tenant-discounts');
  expect(
    await screen.findByRole('heading', { name: '租户折扣' })
  ).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  expect(within(sidebar).getByText('定价与限流')).toBeInTheDocument();
  const discountItems = ['租户折扣', '汇率设置', '时段规则', '租户限流'];
  for (const label of discountItems) {
    expect(
      within(sidebar).getByRole('menuitem', { name: new RegExp(label) })
    ).toBeInTheDocument();
  }
  const breadcrumb = screen.getByLabelText('面包屑');
  expect(within(breadcrumb).getByText('定价与限流')).toBeInTheDocument();
  expect(within(breadcrumb).getByText('租户折扣')).toBeInTheDocument();

  fireEvent.click(
    within(sidebar).getByRole('menuitem', { name: /汇率设置/ })
  );
  expect(
    await screen.findByRole('heading', { name: '汇率设置' })
  ).toBeInTheDocument();
  expect(await screen.findByLabelText('加价默认 bp')).toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();

  fireEvent.click(
    within(sidebar).getByRole('menuitem', { name: /时段规则/ })
  );
  expect(
    await screen.findByRole('heading', { name: '时段规则' })
  ).toBeInTheDocument();
  expect(
    await screen.findByText('暂无时段规则')
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();

  fireEvent.click(
    within(sidebar).getByRole('menuitem', { name: /租户限流/ })
  );
  expect(
    await screen.findByRole('heading', { name: '租户限流' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无租户限流规则')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '新建租户限流' })).toBeInTheDocument();
}, 60000);
