import {
  configure,
  fireEvent,
  render,
  screen,
  within
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { UsageOverview, UsageRequestItem } from '../api/usage';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-011' }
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

const member = {
  id: 'u-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member',
  tenant_id: 'tenant-1'
};

const overview: UsageOverview = {
  requests: 12,
  success_count: 6,
  error_count: 5,
  canceled_count: 1,
  success_rate: 0.5,
  prompt_tokens: 2000,
  completion_tokens: 1456,
  cache_write_tokens: 120,
  cached_input_tokens: 80,
  cache_hit_rate: 0.04,
  total_tokens: 3456,
  cost_micro: 1500000,
  avg_ttft_ms: 120,
  avg_duration_ms: 800,
  days: [{ date: '2026-12-25', requests: 12, tokens: 3456, cost_micro: 1500000 }]
};

const requestItem: UsageRequestItem = {
  request_id: 'req-portal-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  key_id: 'key-1',
  key_prefix: 'sk-mf-Memb',
  key_name: 'member-key',
  user_id: 'u-member',
  model: 'gpt-4o',
  status: 'success',
  error_class: null,
  http_status: 200,
  prompt_tokens: 100,
  completion_tokens: 50,
  cached_input_tokens: 0,
  cache_write_tokens: 0,
  reasoning_tokens: 0,
  total_tokens: 150,
  cost_micro: 2500000,
  currency: 'USD',
  estimated: false,
  ttft_ms: 120,
  duration_ms: 800,
  attempt_count: 1,
  error_message: '',
  created_at: '2026-12-25T01:00:00Z'
};

it('portal 用量页展示 KPI、请求行与按 Key 账单空态', async () => {
  let usageModelsRequests = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return jsonResponse({
          user: member,
          tenant: {
            id: 'tenant-1',
            name: 'Acme',
            slug: 'acme',
            status: 'active'
          }
        });
      }
      if (url === '/api/portal/v1/wallet') {
        return jsonResponse({
          balance: 0,
          currency: 'CNY',
          updated_at: '2026-12-25T06:00:00Z'
        });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({
          items: [
            {
              id: 'model-1',
              name: 'gpt-4o',
              owned_by: 'openai',
              provider_id: 'provider-1',
              provider_name: 'OpenAI',
              protocols: ['openai_chat'],
              description: '',
              thinking_enabled: false,
              reasoning_efforts: []
            }
          ]
        });
      }
      if (url === '/api/portal/v1/usage/models') {
        usageModelsRequests += 1;
        return jsonResponse({ items: ['gpt-4o', 'legacy-model'] });
      }
      if (url.startsWith('/api/portal/v1/usage/overview')) {
        return jsonResponse(overview);
      }
      if (url.startsWith('/api/portal/v1/usage/requests?')) {
        return jsonResponse({
          items: [requestItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/portal/v1/usage/report?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/usage');
  expect(
    await screen.findByRole('heading', { name: '仪表盘' })
  ).toBeInTheDocument();
  expect(screen.getAllByText('仪表盘').length).toBeGreaterThanOrEqual(2);
  const board = document.querySelector<HTMLElement>('.dashboard-stat-board');
  expect(board).not.toBeNull();
  for (const label of [
    '请求数',
    '平均 RPM',
    'Tokens',
    '平均 TPM',
    '缓存命中率',
    '实际费用',
    '平均首包'
  ]) {
    expect(within(board as HTMLElement).getByText(label)).toBeInTheDocument();
  }
  expect(await screen.findByText('12')).toBeInTheDocument();
  expect(
    screen.getByText('成功 6 · 失败 5 · 成功率 50.00% · 取消 1')
  ).toBeInTheDocument();
  expect(screen.getByText('3,456')).toBeInTheDocument();
  expect(screen.getByText('输入 2,000 · 输出 1,456')).toBeInTheDocument();
  expect(screen.getByText('4.00%')).toBeInTheDocument();
  expect(screen.getByText('缓存命中 80 · 写入 120')).toBeInTheDocument();
  expect(screen.queryByText('成本')).not.toBeInTheDocument();
  expect(screen.getByText('¥1.50')).toBeInTheDocument();
  expect(screen.getByText('120 ms')).toBeInTheDocument();
  expect(screen.queryByText('今日用量')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('menuitem', { name: '请求日志' }));
  expect(
    await screen.findByRole('heading', { name: '请求日志' })
  ).toBeInTheDocument();
  expect(await screen.findByText('req-portal-1')).toBeInTheDocument();
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('member-key')).toBeInTheDocument();
  expect(screen.queryByText(/sk-mf-Memb/)).not.toBeInTheDocument();
  expect(
    screen.getByRole('columnheader', { name: '耗时' })
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: '成本' })
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('menuitem', { name: '用量账单' }));
  expect(
    await screen.findByRole('heading', { name: '用量账单' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无账单数据')).toBeInTheDocument();
  expect(usageModelsRequests).toBeGreaterThanOrEqual(1);
}, 60000);
