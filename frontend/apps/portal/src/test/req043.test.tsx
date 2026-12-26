import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  UsageOverview,
  UsageReportItem,
  UsageRequestDetail,
  UsageRequestItem
} from '../api/usage';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';
import { shanghaiTodayRange } from '../pages/usage/format';

configure({ asyncUtilTimeout: 8000 });

afterEach(() => {
  vi.useRealTimers();
});

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-043' }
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

const FIXED_NOW = new Date('2026-12-26T16:30:00.000Z');
const TODAY_FROM = '2026-12-26T16:00:00.000Z';
const TODAY_TO = '2026-12-27T15:59:59.999999Z';
const TODAY_DATE = '2026-12-27';

const member = {
  id: 'u-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member',
  tenant_id: 'tenant-1'
};

const owner = {
  id: 'u-owner',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  tenant_id: 'tenant-1'
};

const meResponse = (user: typeof member | typeof owner): Response =>
  jsonResponse({
    user,
    tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
  });

const walletResponse = (): Response =>
  jsonResponse({
    balance: 0,
    currency: 'CNY',
    updated_at: '2026-12-26T16:00:00Z'
  });

const overview: UsageOverview = {
  requests: 7,
  success_count: 6,
  error_count: 1,
  canceled_count: 0,
  success_rate: 0.75,
  prompt_tokens: 400,
  completion_tokens: 500,
  cache_write_tokens: 60,
  cached_input_tokens: 40,
  total_tokens: 1000,
  cost_micro: 9_990_000,
  upstream_cost_micro: 7_770_000,
  profit_micro: 8_880_000,
  avg_ttft_ms: 120,
  avg_duration_ms: 800,
  days: []
};

const requestItem: UsageRequestItem = {
  request_id: 'req-portal-043',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  key_id: 'key-1',
  key_prefix: 'sk-mf-Memb',
  key_name: 'member-key',
  user_id: 'u-member',
  model: 'gpt-4o',
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  status: 'success',
  error_class: null,
  http_status: 200,
  prompt_tokens: 100,
  completion_tokens: 50,
  cached_input_tokens: 10,
  cache_write_tokens: 5,
  reasoning_tokens: 0,
  total_tokens: 150,
  cost_micro: 2_500_000,
  upstream_cost_micro: 7_700_000,
  currency: 'CNY',
  estimated: false,
  ttft_ms: 120,
  duration_ms: 800,
  attempt_count: 1,
  error_message: '',
  created_at: '2026-12-27T01:00:00Z'
};

const ownerRequestItem: UsageRequestItem = {
  ...requestItem,
  request_id: 'req-portal-owner-2',
  key_id: 'key-2',
  key_prefix: 'sk-mf-Ownr',
  key_name: 'owner-visible-key',
  user_id: 'u-member-2',
  model: 'qwen-max'
};

const reportItem: UsageReportItem = {
  key_id: 'key-1',
  key_prefix: 'sk-mf-Memb',
  key_name: 'member-key',
  requests: 7,
  prompt_tokens: 400,
  completion_tokens: 500,
  total_tokens: 1000,
  cost_micro: 2_500_000,
  upstream_cost_micro: 7_700_000,
  profit_micro: 8_800_000
};

const detail: UsageRequestDetail = {
  ...requestItem,
  price_snapshot: {},
  raw_usage: {},
  attempts: [
    {
      attempt_index: 0,
      channel_id: 'channel-1',
      channel_name: 'openai-main',
      upstream_model: 'gpt-4o-upstream',
      status: 'success',
      error_class: null,
      http_status: 200,
      prompt_tokens: 100,
      completion_tokens: 50,
      cached_input_tokens: 10,
      cache_write_tokens: 5,
      reasoning_tokens: 0,
      total_tokens: 150,
      cost_micro: 2_500_000,
      upstream_cost_micro: 7_700_000,
      ttft_ms: 120,
      duration_ms: 800,
      error_message: '',
      raw_usage: {},
      created_at: '2026-12-27T01:00:00Z'
    }
  ]
};

const activePane = (): HTMLElement => {
  const pane = document.querySelector<HTMLElement>('.ant-tabs-tabpane-active');
  if (!pane) {
    throw new Error('未找到激活的 Tabs 面板');
  }
  return pane;
};

const queryParam = (url: string, name: string): string | null =>
  new URL(url, 'http://localhost').searchParams.get(name);

const rangeValues = (container: HTMLElement): string[] =>
  Array.from(
    container.querySelectorAll<HTMLInputElement>('.ant-picker-range input')
  ).map((input) => input.value);

const mockUsageFetch = (
  urls: {
    overview: string[];
    requests: string[];
    report: string[];
  },
  options: { includeOwnerRequest?: boolean; overviewData?: UsageOverview } = {}
) =>
  vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url === '/api/portal/v1/auth/me') {
      return meResponse(options.includeOwnerRequest ? owner : member);
    }
    if (url === '/api/portal/v1/wallet') {
      return walletResponse();
    }
    if (url.startsWith('/api/portal/v1/usage/overview')) {
      urls.overview.push(url);
      return jsonResponse(options.overviewData ?? overview);
    }
    if (url.startsWith('/api/portal/v1/usage/requests/')) {
      return jsonResponse(detail);
    }
    if (url.startsWith('/api/portal/v1/usage/requests?')) {
      urls.requests.push(url);
      return jsonResponse({
        items: options.includeOwnerRequest
          ? [requestItem, ownerRequestItem]
          : [requestItem],
        total: options.includeOwnerRequest ? 2 : 1,
        page: 1,
        page_size: 20
      });
    }
    if (url.startsWith('/api/portal/v1/usage/report?')) {
      urls.report.push(url);
      return jsonResponse({ items: [reportItem], total: 1, page: 1, page_size: 20 });
    }
    throw new Error(`unexpected fetch ${url}`);
  });

it('shanghaiTodayRange 固定 UTC+8 计算今天并覆盖 UTC 跨日边界', () => {
  const beforeShanghaiMidnight = shanghaiTodayRange(
    new Date('2026-12-26T15:59:59.999Z')
  );
  expect(beforeShanghaiMidnight.from).toBe('2026-12-25T16:00:00.000Z');
  expect(beforeShanghaiMidnight.to).toBe('2026-12-26T15:59:59.999999Z');
  expect(beforeShanghaiMidnight.dayjsStart.format('YYYY-MM-DD')).toBe(
    '2026-12-26'
  );
  expect(beforeShanghaiMidnight.dayjsEnd.format('YYYY-MM-DD')).toBe('2026-12-26');

  const atShanghaiMidnight = shanghaiTodayRange(
    new Date('2026-12-26T16:00:00.000Z')
  );
  expect(atShanghaiMidnight.from).toBe('2026-12-26T16:00:00.000Z');
  expect(atShanghaiMidnight.to).toBe('2026-12-27T15:59:59.999999Z');
  expect(atShanghaiMidnight.dayjsStart.format('YYYY-MM-DD')).toBe('2026-12-27');
  expect(atShanghaiMidnight.dayjsEnd.format('YYYY-MM-DD')).toBe('2026-12-27');
});

it('仪表盘展示今日用量 8 卡片顺序且无成本，默认今天 Asia/Shanghai 范围并 0 console.error', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(FIXED_NOW);
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  vi.stubGlobal('fetch', mockUsageFetch(urls));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();

    const kpiCard = document.querySelector<HTMLElement>('.portal-usage-card');
    expect(kpiCard).not.toBeNull();
    expect(within(kpiCard as HTMLElement).getByText('今日用量')).toBeInTheDocument();
    expect(within(kpiCard as HTMLElement).queryByText('近 7 天用量')).not.toBeInTheDocument();

    const labels = Array.from(
      document.querySelectorAll<HTMLElement>('.usage-kpi-label')
    ).map((node) => node.textContent);
    expect(labels).toEqual([
      '请求数',
      '总 Token',
      '输入',
      '输出',
      '缓存写入',
      '缓存命中',
      '成功率',
      '平均首包'
    ]);
    await waitFor(() => {
      const values = Array.from(
        document.querySelectorAll<HTMLElement>('.usage-kpi-value')
      ).map((node) => node.textContent);
      expect(values).toEqual([
        '7',
        '1,000',
        '400',
        '500',
        '60',
        '40',
        '75.00%',
        '120 ms'
      ]);
    });
    expect(document.querySelectorAll('.usage-kpi-item')).toHaveLength(8);
    document
      .querySelectorAll<HTMLElement>('.usage-kpi-item')
      .forEach((item) => {
        const col = item.closest<HTMLElement>('.ant-col');
        expect(col?.className).toContain('ant-col-xs-12');
        expect(col?.className).toContain('ant-col-md-6');
        expect(col?.className).toContain('ant-col-xl-3');
      });
    expect(screen.queryByText('成本')).not.toBeInTheDocument();
    expect(screen.queryByText('9.99')).not.toBeInTheDocument();
    expect(screen.queryByText('7.77')).not.toBeInTheDocument();
    expect(screen.queryByText('8.88')).not.toBeInTheDocument();

    await waitFor(() => expect(urls.overview).toHaveLength(1));
    expect(queryParam(urls.overview[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(urls.overview[0], 'to')).toBe(TODAY_TO);

    const pane = activePane();
    expect(await within(pane).findByText('req-portal-043')).toBeInTheDocument();
    expect(
      within(pane).getByRole('columnheader', { name: '总 Token' })
    ).toBeInTheDocument();
    expect(
      within(pane).queryByRole('columnheader', { name: '成本' })
    ).not.toBeInTheDocument();
    expect(within(pane).queryByText('2.5')).not.toBeInTheDocument();
    expect(rangeValues(pane)).toEqual([TODAY_DATE, TODAY_DATE]);

    await waitFor(() => expect(urls.requests).toHaveLength(1));
    expect(queryParam(urls.requests[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(urls.requests[0], 'to')).toBe(TODAY_TO);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('账单与请求详情展示消费金额、默认今天且不渲染上游成本与利润', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(FIXED_NOW);
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  vi.stubGlobal('fetch', mockUsageFetch(urls));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: '账单（按 Key）' }));
    await waitFor(() => expect(urls.report).toHaveLength(1));
    expect(queryParam(urls.report[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(urls.report[0], 'to')).toBe(TODAY_TO);

    const reportPane = activePane();
    expect(
      await within(reportPane).findByRole('columnheader', { name: '消费金额' })
    ).toBeInTheDocument();
    expect(
      within(reportPane).queryByRole('columnheader', { name: '成本' })
    ).not.toBeInTheDocument();
    expect(await within(reportPane).findByText('2.5')).toBeInTheDocument();
    expect(within(reportPane).queryByText('7.7')).not.toBeInTheDocument();
    expect(within(reportPane).queryByText('8.8')).not.toBeInTheDocument();
    expect(rangeValues(reportPane)).toEqual([TODAY_DATE, TODAY_DATE]);

    fireEvent.click(screen.getByRole('tab', { name: '请求日志' }));
    const requestsPane = activePane();
    fireEvent.click(
      await within(requestsPane).findByRole('button', { name: '详情' })
    );
    await screen.findByText('请求详情 · req-portal-043');
    const drawer = document.querySelector<HTMLElement>('.ant-drawer-content');
    expect(drawer).not.toBeNull();
    await waitFor(() =>
      expect(
        within(drawer as HTMLElement).getAllByText('消费金额').length
      ).toBeGreaterThanOrEqual(1)
    );
    expect(within(drawer as HTMLElement).queryByText('成本')).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getAllByText('2.5').length
    ).toBeGreaterThanOrEqual(1);
    expect(within(drawer as HTMLElement).queryByText('7.7')).not.toBeInTheDocument();
    expect(within(drawer as HTMLElement).queryByText('8.8')).not.toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('成员与管理员按后端返回的可见范围渲染数据且 0 console.error', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(FIXED_NOW);
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const memberUrls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  vi.stubGlobal('fetch', mockUsageFetch(memberUrls));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    const memberView = renderPortal('/usage');
    const memberKpi = await screen.findByText('今日用量');
    expect(memberKpi).toBeInTheDocument();
    await waitFor(() => {
      const card = document.querySelector<HTMLElement>('.portal-usage-card');
      expect(card).not.toBeNull();
      expect(
        within(card as HTMLElement).getByText('7')
      ).toBeInTheDocument();
    });
    expect(await screen.findByText('req-portal-043')).toBeInTheDocument();
    expect(screen.queryByText('req-portal-owner-2')).not.toBeInTheDocument();
    memberView.unmount();

    const ownerUrls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
    vi.stubGlobal(
      'fetch',
      mockUsageFetch(ownerUrls, {
        includeOwnerRequest: true,
        overviewData: { ...overview, requests: 99, total_tokens: 9000 }
      })
    );
    window.localStorage.setItem('mf_portal_token', 'owner-token');

    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    await waitFor(() => {
      const card = document.querySelector<HTMLElement>('.portal-usage-card');
      expect(card).not.toBeNull();
      expect(
        within(card as HTMLElement).getByText('99')
      ).toBeInTheDocument();
      expect(
        within(card as HTMLElement).getByText('9,000')
      ).toBeInTheDocument();
    });
    expect(await screen.findByText('req-portal-043')).toBeInTheDocument();
    expect(await screen.findByText('req-portal-owner-2')).toBeInTheDocument();
    expect(queryParam(ownerUrls.overview[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(ownerUrls.overview[0], 'to')).toBe(TODAY_TO);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);
