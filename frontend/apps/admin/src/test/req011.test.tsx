import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import dayjs from 'dayjs';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  UsageAttemptItem,
  UsageOverview,
  UsageRequestItem
} from '../api/usage';
import { toUtcEnd, toUtcStart } from '../features/usage/format';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

afterEach(() => {
  vi.useRealTimers();
});

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-011' }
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
  created_at: '2026-12-25T01:00:00Z'
};

const emptyOverview: UsageOverview = {
  requests: 0,
  success_count: 0,
  error_count: 0,
  canceled_count: 0,
  success_rate: 0,
  prompt_tokens: 0,
  completion_tokens: 0,
  total_tokens: 0,
  cost_micro: 0,
  upstream_cost_micro: 0,
  profit_micro: 0,
  avg_ttft_ms: 0,
  avg_duration_ms: 0,
  days: []
};

const requestItem: UsageRequestItem = {
  request_id: 'req-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  key_id: 'key-1',
  key_prefix: 'sk-mf-Abcd',
  key_name: 'prod-key',
  user_id: 'user-1',
  model: 'gpt-4o',
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  status: 'success',
  error_class: null,
  http_status: 200,
  prompt_tokens: 100,
  completion_tokens: 50,
  cached_input_tokens: 10,
  cache_write_tokens: 0,
  reasoning_tokens: 0,
  total_tokens: 150,
  cost_micro: 2500000,
  upstream_cost_micro: 1000000,
  currency: 'USD',
  estimated: false,
  ttft_ms: 120,
  duration_ms: 800,
  attempt_count: 1,
  error_message: '',
  created_at: '2026-12-25T01:00:00Z'
};

const attempt: UsageAttemptItem = {
  attempt_index: 1,
  channel_id: 'channel-2',
  channel_name: 'openai-backup',
  upstream_model: 'gpt-4o-upstream',
  status: 'success',
  error_class: null,
  http_status: 200,
  prompt_tokens: 100,
  completion_tokens: 50,
  cached_input_tokens: 0,
  cache_write_tokens: 0,
  reasoning_tokens: 0,
  total_tokens: 150,
  cost_micro: 1000000,
  upstream_cost_micro: 800000,
  ttft_ms: 90,
  upstream_ttft_ms: 80,
  queue_ms: 5,
  duration_ms: 700,
  error_message: '',
  raw_usage: {},
  perf: {},
  created_at: '2026-12-25T01:00:01Z'
};

const requestDetail = {
  ...requestItem,
  price_snapshot: {},
  raw_usage: {},
  trace_id: 'trace-req-1',
  upstream_model: 'gpt-4o-main',
  provider_id: 'provider-1',
  provider_code: 'openai',
  upstream_request_id: 'upstream-req-1',
  upstream_ttft_ms: 80,
  queue_ms: 5,
  gateway_node: 'gw-1',
  inflight_at_start: 2,
  perf: {},
  dropped_fields: [],
  config_revision: 12,
  pricing_currency: 'USD',
  fx_market_rate: 7.1,
  fx_effective_rate: 7.242,
  fx_markup_bp: 200,
  fx_source: 'provider',
  fx_fetched_at: '2026-12-25T00:59:00Z',
  entry_protocol: 'openai_chat',
  protocol: 'openai_chat',
  model_version: 'v1',
  version_id: 'version-1',
  has_time_schedule: true,
  attempts: [attempt],
  items: []
};

const reportItem = {
  key_id: 'key-1',
  key_prefix: 'sk-mf-Abcd',
  key_name: 'prod-key',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  requests: 1,
  prompt_tokens: 100,
  completion_tokens: 50,
  total_tokens: 150,
  cost_micro: 2500000,
  upstream_cost_micro: 1000000,
  profit_micro: 1500000
};

const tenantsResponse = {
  items: [
    {
      id: 'tenant-1',
      name: 'Acme',
      slug: 'acme',
      status: 'active',
      contact_email: null,
      contact_phone: null,
      remark: '',
      balance: 0,
      created_at: '2026-12-24T01:00:00Z',
      updated_at: '2026-12-24T01:00:00Z'
    }
  ],
  total: 1,
  page: 1,
  page_size: 100
};

const stubDashboardFetch = (overview: UsageOverview): string[] => {
  const urls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      urls.push(url);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/usage/overview')) {
        return jsonResponse(overview);
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  return urls;
};

it('仪表盘用量 KPI 空数据展示零值与空态文案', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date('2026-12-27T05:30:00.000Z'));
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = stubDashboardFetch(emptyOverview);
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/');
  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无用量数据')).toBeInTheDocument();
  expect(
    screen.getAllByText('按北京时间（UTC+8）统计').length
  ).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('请求数')).toBeInTheDocument();
  expect(screen.getByText('总 Token')).toBeInTheDocument();
  expect(screen.getByText('成功率')).toBeInTheDocument();
  expect(screen.getByText('平均首包')).toBeInTheDocument();
  const overviewUrl = urls.find((url) =>
    url.startsWith('/api/admin/v1/usage/overview')
  );
  expect(overviewUrl).toBeDefined();
  const params = new URL(
    overviewUrl as string,
    'http://localhost'
  ).searchParams;
  expect(params.get('from')).toBe('2026-12-20T16:00:00.000Z');
  expect(params.get('to')).toBe('2026-12-27T15:59:59.999999Z');
  expect(params.get('from')).not.toBe('2026-12-27T00:00:00.000Z');
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('仪表盘展示利润与渠道图表，切换周期后重新查询', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date('2026-12-27T05:30:00.000Z'));
  const urls = stubDashboardFetch({
    ...emptyOverview,
    requests: 120,
    success_count: 118,
    error_count: 2,
    success_rate: 118 / 120,
    total_tokens: 700000,
    cost_micro: 10000000,
    upstream_cost_micro: 6000000,
    profit_micro: 4000000,
    avg_ttft_ms: 850,
    avg_duration_ms: 1500,
    days: [
      {
        date: '2026-12-21',
        requests: 50,
        tokens: 300000,
        cost_micro: 4000000,
        upstream_cost_micro: 2400000,
        profit_micro: 1600000
      },
      {
        date: '2026-12-27',
        requests: 70,
        tokens: 400000,
        cost_micro: 6000000,
        upstream_cost_micro: 3600000,
        profit_micro: 2400000
      }
    ],
    channels: [
      {
        channel_id: 'channel-1',
        channel_name: 'deepseek-primary',
        requests: 80,
        success_count: 79,
        error_count: 1,
        avg_ttft_ms: 1200,
        avg_duration_ms: 1800,
        total_tokens: 500000,
        cost_micro: 8000000,
        upstream_cost_micro: 4800000,
        profit_micro: 3200000
      },
      {
        channel_id: 'channel-2',
        channel_name: 'openai-fast',
        requests: 40,
        success_count: 39,
        error_count: 1,
        avg_ttft_ms: 500,
        avg_duration_ms: 900,
        total_tokens: 200000,
        cost_micro: 2000000,
        upstream_cost_micro: 1200000,
        profit_micro: 800000
      }
    ]
  });
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/');
  expect(await screen.findByText('利润分析')).toBeInTheDocument();
  expect(screen.getByText('每日请求数')).toBeInTheDocument();
  expect(screen.getByText('渠道 TTFT 延迟')).toBeInTheDocument();
  expect(screen.getByText('渠道利润贡献')).toBeInTheDocument();
  expect(screen.getAllByText('deepseek-primary')).toHaveLength(2);
  expect(screen.getByText('1200 ms')).toBeInTheDocument();
  expect(screen.getByText('毛利率')).toBeInTheDocument();
  expect(screen.getByText('40.0%')).toBeInTheDocument();
  expect(screen.getByRole('img', { name: '利润趋势折线图' })).toBeInTheDocument();
  expect(screen.getByRole('img', { name: '每日请求数柱状图' })).toBeInTheDocument();
  expect(screen.getByRole('img', { name: '渠道 TTFT 延迟条形图' })).toBeInTheDocument();

  const initialOverview = urls.find((url) =>
    url.startsWith('/api/admin/v1/usage/overview')
  );
  expect(initialOverview).toBeDefined();
  expect(
    new URL(initialOverview as string, 'http://localhost').searchParams.get('from')
  ).toBe('2026-12-20T16:00:00.000Z');

  fireEvent.click(screen.getByText('今日'));
  expect(await screen.findByText('用量概览（今日）')).toBeInTheDocument();
  await waitFor(() => {
    const todayOverview = urls
      .filter((url) => url.startsWith('/api/admin/v1/usage/overview'))
      .find(
        (url) =>
          new URL(url, 'http://localhost').searchParams.get('from') ===
          '2026-12-26T16:00:00.000Z'
      );
    expect(todayOverview).toBeDefined();
  });
});

it('仪表盘接口失败展示错误与重试、KPI 为占位符且不渲染图表', async () => {
  let overviewCalls = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/usage/overview')) {
        overviewCalls += 1;
        if (overviewCalls === 1) {
          return jsonResponse(
            { error: { code: 'overview_failed', message: '统计服务不可用' } },
            500
          );
        }
        return jsonResponse({ ...emptyOverview, requests: 5 });
      }
      if (url.startsWith('/api/admin/v1/recharge-orders')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/');
  expect(
    await screen.findByText('统计服务不可用')
  ).toBeInTheDocument();
  expect(screen.getByText(/错误码：overview_failed/)).toBeInTheDocument();
  expect(screen.getAllByText('—').length).toBeGreaterThan(0);
  expect(screen.queryByText('暂无用量数据')).not.toBeInTheDocument();
  expect(screen.queryByText('利润分析')).not.toBeInTheDocument();
  expect(screen.getByText('请求数')).toBeInTheDocument();

  fireEvent.click(
    screen.getAllByRole('button', { name: /重\s*试/ })[0]
  );
  await waitFor(() => expect(overviewCalls).toBe(2));
  expect(await screen.findByText('利润分析')).toBeInTheDocument();
  expect(screen.queryByText('统计服务不可用')).not.toBeInTheDocument();
}, 60000);

it('用量日志页仅展示请求日志，筛选发送查询参数并展示空态', async () => {
  const requestsUrls: string[] = [];
  const reportUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/usage/requests?')) {
        requestsUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/usage/report?')) {
        reportUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/models')) {
        return jsonResponse({
          items: [{ name: 'gpt-4o' }, { name: 'deepseek-v4.1-flash' }],
          total: 2,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const today = dayjs();
  const todayFrom = toUtcStart(today);
  const todayTo = toUtcEnd(today);
  const todayText = today.format('YYYY-MM-DD');
  const queryOf = (url: string | undefined) =>
    new URL(url as string, 'http://localhost').searchParams;
  const expectTodayRange = (url: string | undefined) => {
    expect(url).toBeDefined();
    const params = queryOf(url);
    expect(params.get('from')).toBe(todayFrom);
    expect(params.get('to')).toBe(todayTo);
    return params;
  };

  renderAdmin('/usage-logs');
  expect(
    await screen.findByRole('heading', { name: '用量日志' })
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();
  expect(await screen.findByText('暂无用量记录')).toBeInTheDocument();
  expect(screen.getByPlaceholderText('开始日期')).toHaveValue(todayText);
  expect(screen.getByPlaceholderText('结束日期')).toHaveValue(todayText);
  const initialParams = expectTodayRange(requestsUrls[0]);
  expect(initialParams.get('page')).toBe('1');
  expect(initialParams.get('page_size')).toBe('10');
  expect(initialParams.get('keyword')).toBeNull();
  expect(initialParams.get('model')).toBeNull();

  fireEvent.change(screen.getByLabelText('搜索用量日志'), {
    target: { value: 'req-1' }
  });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() => {
    const params = expectTodayRange(requestsUrls.at(-1));
    expect(params.get('keyword')).toBe('req-1');
    expect(params.get('model')).toBeNull();
  });

  fireEvent.mouseDown(screen.getByLabelText('模型'));
  fireEvent.click(
    await screen.findByText('gpt-4o', {
      selector: '.ant-select-item-option-content'
    })
  );
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() => {
    const params = expectTodayRange(requestsUrls.at(-1));
    expect(params.get('keyword')).toBe('req-1');
    expect(params.get('model')).toBe('gpt-4o');
  });
  // 条件不变时再次点击搜索/重置也必须刷新列表。
  await waitFor(() =>
    expect(
      screen.getByRole('button', { name: /搜\s*索/ })
    ).not.toHaveClass('ant-btn-loading')
  );
  const beforeRepeatSearch = requestsUrls.length;
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(requestsUrls.length).toBeGreaterThan(beforeRepeatSearch)
  );
  {
    const params = expectTodayRange(requestsUrls.at(-1));
    expect(params.get('keyword')).toBe('req-1');
    expect(params.get('model')).toBe('gpt-4o');
  }
  const beforeReset = requestsUrls.length;
  fireEvent.click(screen.getByRole('button', { name: /重\s*置/ }));
  await waitFor(() => expect(requestsUrls.length).toBeGreaterThan(beforeReset));
  await waitFor(() => {
    const params = expectTodayRange(requestsUrls.at(-1));
    expect(params.get('keyword')).toBeNull();
    expect(params.get('model')).toBeNull();
  });
  const beforeRepeatReset = requestsUrls.length;
  fireEvent.click(screen.getByRole('button', { name: /重\s*置/ }));
  await waitFor(() =>
    expect(requestsUrls.length).toBeGreaterThan(beforeRepeatReset)
  );
  {
    const params = expectTodayRange(requestsUrls.at(-1));
    expect(params.get('keyword')).toBeNull();
    expect(params.get('model')).toBeNull();
  }
  expect(reportUrls).toHaveLength(0);
}, 60000);

it('账单报表独立页按维度筛选发送查询参数并展示空态', async () => {
  const reportUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/usage/report?')) {
        reportUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/models')) {
        return jsonResponse({
          items: [{ name: 'gpt-4o' }],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse(tenantsResponse);
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/billing-reports');
  expect(
    await screen.findByRole('heading', { name: '账单报表' })
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab')).not.toBeInTheDocument();
  const breadcrumb = screen.getByLabelText('面包屑');
  expect(within(breadcrumb).getByText('财务与账单')).toBeInTheDocument();
  expect(within(breadcrumb).getByText('账单报表')).toBeInTheDocument();
  expect(await screen.findByText('暂无账单数据')).toBeInTheDocument();
  expect(reportUrls[0]).toBe(
    '/api/admin/v1/usage/report?page=1&page_size=10&group_by=tenant'
  );

  const reportModelInput = screen.getByLabelText('筛选报表模型');
  fireEvent.mouseDown(
    reportModelInput.closest('.ant-select-selector') as HTMLElement
  );
  const reportModelOptions = await screen.findAllByText('gpt-4o', {
    selector: '.ant-select-item-option-content'
  });
  fireEvent.click(reportModelOptions[reportModelOptions.length - 1]);
  await waitFor(() =>
    expect(reportUrls.at(-1)).toBe(
      '/api/admin/v1/usage/report?page=1&page_size=10&group_by=tenant&model=gpt-4o'
    )
  );
}, 60000);

it('请求详情抽屉展示请求字段与上游尝试', async () => {
  const detailUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/usage/requests?')) {
        return jsonResponse({
          items: [requestItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage/requests/req-1') {
        detailUrls.push(url);
        return jsonResponse(requestDetail);
      }
      if (url.startsWith('/api/admin/v1/usage/report?')) {
        return jsonResponse({
          items: [reportItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/models')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/tenants?')) {
        return jsonResponse(tenantsResponse);
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const usageView = renderAdmin('/usage-logs');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '详情' }));
  expect(await screen.findByText('上游尝试')).toBeInTheDocument();
  expect(await screen.findByText('openai-backup')).toBeInTheDocument();
  expect(screen.getAllByText('gpt-4o-upstream').length).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('扣费明细')).toBeInTheDocument();
  expect(screen.getByText('暂无扣费明细')).toBeInTheDocument();
  expect(screen.getByText('调用方')).toBeInTheDocument();
  expect(screen.getByText('链路追踪')).toBeInTheDocument();
  expect(screen.getByText('模型与路由')).toBeInTheDocument();
  expect(screen.getAllByText('耗时').length).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('trace-req-1')).toBeInTheDocument();
  // 开启时段规则的模型即使请求落在其他时段，也展示时间规则行（表头之外还有详情行）。
  expect(screen.getAllByText('时间规则').length).toBeGreaterThanOrEqual(2);
  expect(screen.getByText('其他时段 · 1×')).toBeInTheDocument();
  expect(
    document.querySelector('.usage-detail-pair')?.textContent
  ).not.toContain('汇率');
  expect(
    screen.queryByRole('columnheader', { name: '汇率' })
  ).not.toBeInTheDocument();
  expect(detailUrls).toEqual(['/api/admin/v1/usage/requests/req-1']);
  expect(screen.queryByText('暂无上游尝试')).not.toBeInTheDocument();

  const drawerClose = document.querySelector<HTMLButtonElement>(
    '.ant-drawer-close'
  );
  if (!drawerClose) {
    throw new Error('drawer close button missing');
  }
  fireEvent.click(drawerClose);
  await waitFor(() =>
    expect(screen.queryByText('上游尝试')).not.toBeInTheDocument()
  );

  usageView.unmount();
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  renderAdmin('/billing-reports');
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(screen.queryByText(/sk-mf-Abcd · prod-key/)).not.toBeInTheDocument();
  expect(errorSpy.mock.calls.flat().join(' ')).not.toContain(
    "'index' parameter of 'rowKey'"
  );
  errorSpy.mockRestore();
}, 60000);
