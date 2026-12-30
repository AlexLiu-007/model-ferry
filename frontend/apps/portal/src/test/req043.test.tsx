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
import { shanghaiRecentRange, shanghaiTodayRange } from '../pages/usage/format';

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
  cache_hit_rate: 0.1,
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
  client_ip: '203.0.113.9',
  user_agent: 'portal-test-agent/1.0',
  pricing_currency: 'USD',
  fx_market_rate: 7.1,
  fx_effective_rate: 7.242,
  fx_markup_bp: 200,
  queue_ms: 10,
  entry_protocol: 'openai_chat',
  protocol: 'openai_chat',
  dropped_fields: ['stop', 'top_k'],
  trace_id: 'trace-portal-043',
  model_version: 'v1',
  config_revision: 42,
  items: [
    {
      item_code: 'text_output',
      quantity_micro: 50_000_000,
      unit_price_micro: 10_000_000,
      per_units: 1_000_000,
      unit: 'token',
      pricing_currency: 'USD',
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      sale_discount_source: 'none',
      stream: true,
      output_tps: 62.5
    },
    {
      item_code: 'text_input',
      quantity_micro: 100_000_000,
      unit_price_micro: 2_000_000,
      per_units: 1_000_000,
      unit: 'token',
      pricing_currency: 'USD',
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      sale_discount_source: 'none',
      stream: true,
      output_tps: 62.5
    },
    {
      item_code: 'cache_read',
      quantity_micro: 10_000_000,
      unit_price_micro: 100_000,
      per_units: 1_000_000,
      unit: 'token',
      pricing_currency: 'USD',
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      sale_discount_source: 'none',
      stream: true,
      output_tps: 62.5
    },
    {
      item_code: 'cache_write_h',
      quantity_micro: 5_000_000,
      unit_price_micro: 5_000_000,
      per_units: 1_000_000,
      unit: 'token',
      pricing_currency: 'USD',
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      sale_discount_source: 'none',
      stream: true,
      output_tps: 62.5
    },
    {
      item_code: 'cache_write_m',
      quantity_micro: 0,
      unit_price_micro: 2_500_000,
      per_units: 1_000_000,
      unit: 'token',
      pricing_currency: 'USD',
      time_rule_key: null,
      time_multiplier_bp: 10000,
      group_multiplier_bp: 10000,
      sale_discount_source: 'none',
      stream: true,
      output_tps: 62.5
    }
  ],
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
  options: {
    includeOwnerRequest?: boolean;
    overviewData?: UsageOverview;
    detailData?: UsageRequestDetail;
  } = {}
) =>
  vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url === '/api/portal/v1/auth/me') {
      return meResponse(options.includeOwnerRequest ? owner : member);
    }
    if (url === '/api/portal/v1/wallet') {
      return walletResponse();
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
          },
          {
            id: 'model-2',
            name: 'deepseek-v4.1-flash',
            owned_by: 'deepseek',
            provider_id: 'provider-2',
            provider_name: 'DeepSeek',
            protocols: ['openai_chat', 'openai_responses'],
            description: '',
            thinking_enabled: true,
            reasoning_efforts: ['low', 'medium', 'high']
          }
        ]
      });
    }
    if (url.startsWith('/api/portal/v1/usage/overview')) {
      urls.overview.push(url);
      return jsonResponse(options.overviewData ?? overview);
    }
    if (url.startsWith('/api/portal/v1/usage/requests/')) {
      return jsonResponse(options.detailData ?? detail);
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

it('仪表盘展示统一指标看板与 Top 列表，请求日志独立成页并 0 console.error', async () => {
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

    const board = document.querySelector<HTMLElement>(
      '.dashboard-stat-board'
    );
    expect(board).not.toBeNull();
    const stats = board as HTMLElement;
    for (const label of [
      '请求数',
      '平均 RPM',
      'Tokens',
      '平均 TPM',
      '缓存命中率',
      '实际费用',
      '平均首包'
    ]) {
      expect(within(stats).getByText(label)).toBeInTheDocument();
    }
    await waitFor(() => {
      expect(within(stats).getByText('7')).toBeInTheDocument();
      expect(
        within(stats).getByText('成功 6 · 失败 1 · 成功率 75.00%')
      ).toBeInTheDocument();
      expect(within(stats).getByText('0.23')).toBeInTheDocument();
      expect(within(stats).getByText('1,000')).toBeInTheDocument();
      expect(within(stats).getByText('输入 400 · 输出 500')).toBeInTheDocument();
      expect(within(stats).getByText('33.3')).toBeInTheDocument();
      expect(within(stats).getByText('10.00%')).toBeInTheDocument();
      expect(within(stats).getByText('缓存命中 40 · 写入 60')).toBeInTheDocument();
      expect(within(stats).getByText('¥9.99')).toBeInTheDocument();
      expect(within(stats).getByText('120 ms')).toBeInTheDocument();
      expect(within(stats).getByText('平均耗时 800 ms')).toBeInTheDocument();
    });
    expect(
      within(stats).getByText('10.00%').closest('.dashboard-stat-card')?.getAttribute('title')
    ).toBe('缓存总量 100 · 缓存命中 40 · 缓存写入 60');
    expect(await screen.findByText('模型 Top 5 · 今日')).toBeInTheDocument();
    expect(await screen.findByText('API Key Top 5 · 今日')).toBeInTheDocument();
    expect(await screen.findByText('member-key')).toBeInTheDocument();
    expect(screen.queryByText('今日用量')).not.toBeInTheDocument();
    expect(screen.queryByText('成本')).not.toBeInTheDocument();
    expect(screen.queryByText('利润')).not.toBeInTheDocument();
    expect(screen.queryByText('7.77')).not.toBeInTheDocument();
    expect(screen.queryByText('8.88')).not.toBeInTheDocument();

    await waitFor(() => expect(urls.overview).toHaveLength(1));
    expect(queryParam(urls.overview[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(urls.overview[0], 'to')).toBe(TODAY_TO);
    expect(urls.requests).toHaveLength(0);
    await waitFor(() => expect(urls.report).toHaveLength(2));
    expect(
      urls.report.every(
        (url) =>
          queryParam(url, 'from') === TODAY_FROM &&
          queryParam(url, 'to') === TODAY_TO &&
          queryParam(url, 'page_size') === '5'
      )
    ).toBe(true);

    fireEvent.click(screen.getByRole('menuitem', { name: '请求日志' }));
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
    const requestCell = await screen.findByText('req-portal-043');
    expect(requestCell).toBeInTheDocument();
    const page = document.querySelector<HTMLElement>('.request-log-card');
    expect(page).not.toBeNull();
    const pageElement = page as HTMLElement;
    const tokenHeaders = within(pageElement)
      .getAllByRole('columnheader')
      .map((header) => header.textContent?.trim())
      .filter((title) => title?.includes('Tokens'));
    expect(tokenHeaders).toEqual([
      '输入 Tokens',
      '输出 Tokens',
      '缓存 Tokens',
      '总 Tokens'
    ]);
    const requestRow = requestCell.closest('tr');
    expect(requestRow).not.toBeNull();
    expect(within(requestRow as HTMLElement).getByText('150')).toBeInTheDocument();
    expect(within(requestRow as HTMLElement).getByText('100')).toBeInTheDocument();
    expect(within(requestRow as HTMLElement).getByText('50')).toBeInTheDocument();
    expect(
      within(requestRow as HTMLElement)
        .getByText('15')
        .getAttribute('title')
    ).toBe('缓存命中 10 · 缓存写入 5');
    expect(
      within(pageElement).queryByRole('columnheader', { name: '成本' })
    ).not.toBeInTheDocument();
    expect(within(pageElement).queryByText('2.5')).not.toBeInTheDocument();
    expect(rangeValues(pageElement)).toEqual([TODAY_DATE, TODAY_DATE]);

    await waitFor(() => expect(urls.requests).toHaveLength(1));
    expect(queryParam(urls.requests[0], 'from')).toBe(TODAY_FROM);
    expect(queryParam(urls.requests[0], 'to')).toBe(TODAY_TO);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('用量账单与请求详情展示消费金额、默认今天且不渲染上游成本与利润', async () => {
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
    await waitFor(() => expect(urls.report).toHaveLength(2));

    fireEvent.click(screen.getByRole('menuitem', { name: '用量账单' }));
    expect(
      await screen.findByRole('heading', { name: '用量账单' })
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(
        urls.report.some((url) => queryParam(url, 'page_size') === '10')
      ).toBe(true)
    );
    const reportUrl = urls.report.find(
      (url) => queryParam(url, 'page_size') === '10'
    ) as string;
    expect(queryParam(reportUrl, 'from')).toBe(TODAY_FROM);
    expect(queryParam(reportUrl, 'to')).toBe(TODAY_TO);
    expect(queryParam(reportUrl, 'group_by')).toBe('key');

    expect(
      screen.getByRole('columnheader', { name: '消费金额' })
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('columnheader', { name: '成本' })
    ).not.toBeInTheDocument();
    const reportModelFilter = screen.getByLabelText('模型');
    expect(reportModelFilter).toBeInTheDocument();
    fireEvent.mouseDown(
      reportModelFilter.closest('.ant-select-selector') as HTMLElement
    );
    fireEvent.click(
      await screen.findByText('gpt-4o', {
        selector: '.ant-select-item-option-content'
      })
    );
    await waitFor(() =>
      expect(
        urls.report.some((url) => queryParam(url, 'model') === 'gpt-4o')
      ).toBe(true)
    );
    expect(await screen.findByText('member-key')).toBeInTheDocument();
    expect(screen.queryByText(/sk-mf-Memb/)).not.toBeInTheDocument();
    expect(await screen.findByText('2.5')).toBeInTheDocument();
    expect(screen.queryByText('7.7')).not.toBeInTheDocument();
    expect(screen.queryByText('8.8')).not.toBeInTheDocument();
    expect(rangeValues(document.body)).toEqual([TODAY_DATE, TODAY_DATE]);

    fireEvent.click(screen.getByRole('menuitem', { name: '请求日志' }));
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
    const page = document.querySelector<HTMLElement>('.request-log-card');
    expect(page).not.toBeNull();
    fireEvent.click(
      await within(page as HTMLElement).findByRole('button', { name: '详情' })
    );
    await screen.findByText('调用详情');
    const drawer = document.querySelector<HTMLElement>('.ant-drawer-content');
    expect(drawer).not.toBeNull();
    await waitFor(() =>
      expect(
        within(drawer as HTMLElement).getAllByText('消费金额').length
      ).toBeGreaterThanOrEqual(1)
    );
    expect(
      within(drawer as HTMLElement).getAllByText('req-portal-043').length
    ).toBeGreaterThanOrEqual(1);
    expect(
      within(drawer as HTMLElement).getByText('调用方')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('模型与路由')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('计费')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('member-key')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('203.0.113.9')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('portal-test-agent/1.0')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('已忽略字段')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('stop')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('top_k')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText(/sk-mf-Memb/)
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText(/成本/)
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getAllByText('¥2.5').length
    ).toBeGreaterThanOrEqual(1);
    expect(
      within(drawer as HTMLElement).getAllByText('缓存命中').length
    ).toBeGreaterThanOrEqual(2);
    expect(
      within(drawer as HTMLElement).getAllByText('缓存写入(min)').length
    ).toBeGreaterThanOrEqual(2);
    expect(
      within(drawer as HTMLElement).getAllByText('缓存写入(hour)').length
    ).toBeGreaterThanOrEqual(2);
    expect(
      within(drawer as HTMLElement).queryByText('cache_read')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('cache_write_h')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('cache_write_m')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('text_input')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('text_output')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('USD 0.1 / 1,000,000 token')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('USD 2 / 1,000,000 token')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('USD 5 / 1,000,000 token')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('USD 2.5 / 1,000,000 token')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('USD 10 / 1,000,000 token')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText(/推理/)
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText(/技术详情/)
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('时间规则')
    ).not.toBeInTheDocument();
    // 门户不展示渠道、上游模型与上游内部信息。
    expect(
      within(drawer as HTMLElement).queryByText('渠道')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('openai-main')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('gpt-4o-upstream')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).queryByText('尝试记录')
    ).not.toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('/v1/chat/completions')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('渠道返回')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText('汇率')
    ).toBeInTheDocument();
    expect(
      within(drawer as HTMLElement).getByText(
        'USD→CNY 生效 7.242（市场 7.1，加价 200 bp）'
      )
    ).toBeInTheDocument();
    expect(within(drawer as HTMLElement).queryByText('7.7')).not.toBeInTheDocument();
    expect(within(drawer as HTMLElement).queryByText('8.8')).not.toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('人民币定价请求详情不展示汇率', async () => {
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  const cnyDetail: UsageRequestDetail = {
    ...detail,
    pricing_currency: 'CNY',
    fx_market_rate: 1,
    fx_effective_rate: 1,
    fx_markup_bp: 0,
    items: (detail.items ?? []).map((item) => ({
      ...item,
      pricing_currency: 'CNY',
      fx_market_rate: 1,
      fx_effective_rate: 1,
      fx_markup_bp: 0
    }))
  };
  vi.stubGlobal('fetch', mockUsageFetch(urls, { detailData: cnyDetail }));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/requests');
  expect(
    await screen.findByRole('heading', { name: '请求日志' })
  ).toBeInTheDocument();
  const page = document.querySelector<HTMLElement>('.request-log-card');
  expect(page).not.toBeNull();
  fireEvent.click(
    await within(page as HTMLElement).findByRole('button', { name: '详情' })
  );
  await screen.findByText('调用详情');
  const drawer = document.querySelector<HTMLElement>('.ant-drawer-content');
  expect(drawer).not.toBeNull();
  await waitFor(() =>
    expect(
      within(drawer as HTMLElement).getAllByText('消费金额').length
    ).toBeGreaterThanOrEqual(1)
  );
  expect(
    within(drawer as HTMLElement).queryByText('汇率')
  ).not.toBeInTheDocument();
}, 30000);

it('请求详情结构化展示 JSON 错误信息并折叠原始内容', async () => {
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  const errorDetail: UsageRequestDetail = {
    ...detail,
    status: 'error',
    error_class: 'invalid_request',
    http_status: 400,
    error_message:
      '{"code":"GW_REQUEST_INVALID","detail":"Unsupported parameter: \'max_tokens\' is not supported with this model. Use \'max_completion_tokens\' instead.","request_id":"err-req-portal"}'
  };
  vi.stubGlobal('fetch', mockUsageFetch(urls, { detailData: errorDetail }));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/requests');
  expect(
    await screen.findByRole('heading', { name: '请求日志' })
  ).toBeInTheDocument();
  const page = document.querySelector<HTMLElement>('.request-log-card');
  expect(page).not.toBeNull();
  fireEvent.click(
    await within(page as HTMLElement).findByRole('button', { name: '详情' })
  );
  await screen.findByText('调用详情');
  const drawer = document.querySelector<HTMLElement>('.ant-drawer-content');
  expect(drawer).not.toBeNull();
  const drawerElement = drawer as HTMLElement;
  await waitFor(() =>
    expect(within(drawerElement).getByText('错误信息')).toBeInTheDocument()
  );
  expect(
    within(drawerElement).getByText(
      "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."
    )
  ).toBeInTheDocument();
  expect(
    within(drawerElement).getByText('GW_REQUEST_INVALID')
  ).toBeInTheDocument();
  expect(within(drawerElement).getByText('err-req-portal')).toBeInTheDocument();
  expect(within(drawerElement).getByText('查看原始错误')).toBeInTheDocument();
  expect(
    within(drawerElement).queryByText('查看上游响应')
  ).not.toBeInTheDocument();
  expect(
    drawerElement.querySelector('.usage-detail-error__message')?.textContent
  ).toBe(
    "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."
  );
  expect(
    drawerElement.querySelector('.usage-detail-error__raw-json')?.textContent
  ).toContain('"code": "GW_REQUEST_INVALID"');
  // 门户详情不展示内部渠道/上游信息。
  expect(
    within(drawerElement).queryByText('openai-main')
  ).not.toBeInTheDocument();
  expect(
    within(drawerElement).queryByText('gpt-4o-upstream')
  ).not.toBeInTheDocument();
}, 30000);

it('请求日志搜索按钮应用全部筛选并在条件不变时也刷新数据', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(FIXED_NOW);
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  vi.stubGlobal('fetch', mockUsageFetch(urls));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    renderPortal('/requests');
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
    await waitFor(() => expect(urls.requests).toHaveLength(1));

    const page = document.querySelector<HTMLElement>('.request-log-card');
    expect(page).not.toBeNull();
    const pageElement = page as HTMLElement;
    const keywordInput = within(pageElement).getByLabelText('搜索用量日志');
    const modelSelect = within(pageElement).getByLabelText('模型');
    fireEvent.change(keywordInput, { target: { value: 'req-portal-043' } });
    fireEvent.mouseDown(modelSelect);
    fireEvent.click(
      await screen.findByText('gpt-4o', {
        selector: '.ant-select-item-option-content'
      })
    );
    fireEvent.click(
      within(pageElement).getByRole('button', { name: /搜\s*索/ })
    );

    await waitFor(() => expect(urls.requests).toHaveLength(2));
    const lastUrl = urls.requests[1];
    expect(queryParam(lastUrl, 'keyword')).toBe('req-portal-043');
    expect(queryParam(lastUrl, 'model')).toBe('gpt-4o');
    expect(queryParam(lastUrl, 'page')).toBe('1');
    expect(queryParam(lastUrl, 'from')).toBe(TODAY_FROM);
    expect(queryParam(lastUrl, 'to')).toBe(TODAY_TO);

    await waitFor(() =>
      expect(
        within(pageElement).getByRole('button', { name: /搜\s*索/ })
      ).toBeEnabled()
    );
    fireEvent.click(
      within(pageElement).getByRole('button', { name: /搜\s*索/ })
    );
    await waitFor(() => expect(urls.requests).toHaveLength(3));
    expect(queryParam(urls.requests[2], 'keyword')).toBe('req-portal-043');
    expect(queryParam(urls.requests[2], 'model')).toBe('gpt-4o');
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('近 7 天调用趋势渲染折线图与柱状图并支持消费指标切换', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(FIXED_NOW);
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  const trendData: UsageOverview = {
    ...overview,
    days: [
      { date: '2026-12-21', requests: 3, tokens: 320, cost_micro: 1_000_000 },
      { date: '2026-12-22', requests: 5, tokens: 520, cost_micro: 2_000_000 },
      { date: '2026-12-23', requests: 2, tokens: 240, cost_micro: 800_000 },
      { date: '2026-12-24', requests: 8, tokens: 880, cost_micro: 3_200_000 },
      { date: '2026-12-25', requests: 6, tokens: 640, cost_micro: 2_500_000 },
      { date: '2026-12-26', requests: 4, tokens: 410, cost_micro: 1_700_000 },
      { date: '2026-12-27', requests: 7, tokens: 1_000, cost_micro: 9_990_000 }
    ]
  };
  vi.stubGlobal('fetch', mockUsageFetch(urls, { overviewData: trendData }));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    expect(await screen.findByText('今日调用趋势')).toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: '请求数折线图' })
    ).toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: 'Token 消耗柱状图' })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByText('消费'));
    expect(
      await screen.findByRole('img', { name: '消费金额柱状图' })
    ).toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('今日图表按时段展示每小时请求数、TPM 与首 Token 延迟', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date('2026-12-27T06:30:00.000Z'));
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const urls = { overview: [] as string[], requests: [] as string[], report: [] as string[] };
  const hourlyData: UsageOverview = {
    ...overview,
    days: [],
    hours: [
      {
        hour: '2026-12-27T02:00:00+08:00',
        requests: 2,
        tokens: 120,
        avg_ttft_ms: 800
      },
      {
        hour: '2026-12-27T09:00:00+08:00',
        requests: 5,
        tokens: 300,
        avg_ttft_ms: 1200
      },
      {
        hour: '2026-12-27T14:00:00+08:00',
        requests: 1,
        tokens: 60,
        avg_ttft_ms: null
      }
    ]
  };
  vi.stubGlobal('fetch', mockUsageFetch(urls, { overviewData: hourlyData }));
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    expect(await screen.findByText('每小时请求数')).toBeInTheDocument();
    expect(screen.getByText('每小时 TPM')).toBeInTheDocument();
    expect(screen.getByText('平均首 Token 延迟')).toBeInTheDocument();

    const requestChart = screen.getByRole('img', {
      name: '每小时请求数柱状图'
    });
    expect(within(requestChart).getByText('10:00')).toBeInTheDocument();
    expect(within(requestChart).getByText('14:00')).toBeInTheDocument();
    expect(within(requestChart).queryByText('12-27')).not.toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: '每小时 TPM 柱状图' })
    ).toBeInTheDocument();
    expect(
      screen.getByRole('img', { name: '平均首 Token 延迟折线图' })
    ).toBeInTheDocument();
    expect(screen.queryByText('今日调用趋势')).not.toBeInTheDocument();

    fireEvent.click(screen.getByText('近一周'));
    expect(await screen.findByText('近一周调用趋势')).toBeInTheDocument();
    expect(screen.queryByText('每小时请求数')).not.toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);

it('仪表盘周期筛选默认今日并支持近一周/近一个月/近半年/近一年', async () => {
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
    await waitFor(() => expect(urls.overview).toHaveLength(1));
    expect(screen.getByText('今日平均每分钟请求数')).toBeInTheDocument();
    expect(await screen.findByText('今日调用趋势')).toBeInTheDocument();
    expect(
      urls.overview.some(
        (url) =>
          queryParam(url, 'from') === TODAY_FROM &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);

    fireEvent.click(screen.getByText('近一周'));
    await waitFor(() => expect(urls.overview).toHaveLength(2));
    expect(
      urls.overview.some(
        (url) =>
          queryParam(url, 'from') === shanghaiRecentRange(7, FIXED_NOW).from &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(
      await screen.findByText('近一周平均每分钟请求数')
    ).toBeInTheDocument();
    expect(await screen.findByText('近一周调用趋势')).toBeInTheDocument();

    fireEvent.click(screen.getByText('近一个月'));
    await waitFor(() => expect(urls.overview).toHaveLength(3));
    expect(
      urls.overview.some(
        (url) =>
          queryParam(url, 'from') ===
            shanghaiRecentRange(30, FIXED_NOW).from &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(
      await screen.findByText('近一个月平均每分钟请求数')
    ).toBeInTheDocument();

    fireEvent.click(screen.getByText('近半年'));
    await waitFor(() => expect(urls.overview).toHaveLength(4));
    expect(
      urls.overview.some(
        (url) =>
          queryParam(url, 'from') ===
            shanghaiRecentRange(183, FIXED_NOW).from &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(
      await screen.findByText('近半年平均每分钟请求数')
    ).toBeInTheDocument();

    fireEvent.click(screen.getByText('近一年'));
    await waitFor(() => expect(urls.overview).toHaveLength(5));
    expect(
      urls.overview.some(
        (url) =>
          queryParam(url, 'from') ===
            shanghaiRecentRange(365, FIXED_NOW).from &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(
      await screen.findByText('近一年平均每分钟请求数')
    ).toBeInTheDocument();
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
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    await waitFor(() => {
      const board = document.querySelector<HTMLElement>(
        '.dashboard-stat-board'
      );
      expect(board).not.toBeNull();
      expect(
        within(board as HTMLElement).getByText('7')
      ).toBeInTheDocument();
      expect(
        within(board as HTMLElement).getByText('1,000')
      ).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('menuitem', { name: '请求日志' }));
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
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
      const board = document.querySelector<HTMLElement>(
        '.dashboard-stat-board'
      );
      expect(board).not.toBeNull();
      expect(
        within(board as HTMLElement).getByText('99')
      ).toBeInTheDocument();
      expect(
        within(board as HTMLElement).getByText('9,000')
      ).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('menuitem', { name: '请求日志' }));
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
    expect(await screen.findByText('req-portal-043')).toBeInTheDocument();
    expect(await screen.findByText('req-portal-owner-2')).toBeInTheDocument();
    expect(
      ownerUrls.overview.some(
        (url) =>
          queryParam(url, 'from') === TODAY_FROM &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(
      ownerUrls.requests.some(
        (url) =>
          queryParam(url, 'from') === TODAY_FROM &&
          queryParam(url, 'to') === TODAY_TO
      )
    ).toBe(true);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 30000);
