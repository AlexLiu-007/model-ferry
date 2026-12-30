import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  UsageAttemptItem,
  UsageRequestDetail,
  UsageRequestItem,
  UsageRequestItemDetail
} from '../api/usage';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

afterEach(() => {
  vi.useRealTimers();
});

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-038' }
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

const requestItem: UsageRequestItem = {
  request_id: 'req-038',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  key_id: 'key-1',
  key_prefix: 'sk-mf-Abcd',
  key_name: 'prod-key',
  user_id: 'user-1',
  model: 'gpt-4o',
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  status: 'error',
  error_class: 'upstream_unavailable',
  http_status: 502,
  prompt_tokens: 450,
  completion_tokens: 0,
  cached_input_tokens: 0,
  cache_write_tokens: 0,
  reasoning_tokens: 0,
  total_tokens: 450,
  cost_micro: 7_242_000,
  upstream_cost_micro: 3_550_000,
  currency: 'CNY',
  estimated: false,
  ttft_ms: 110,
  duration_ms: 900,
  attempt_count: 1,
  error_message:
    '{"code":"GW_REQUEST_INVALID","detail":"Unsupported parameter: \'max_tokens\' is not supported with this model. Use \'max_completion_tokens\' instead.","request_id":"err-req-038"}',
  created_at: '2026-12-27T01:00:00Z'
};

const item: UsageRequestItemDetail = {
  item_code: 'text_input',
  alias_name: 'gpt-4o',
  upstream_model: 'gpt-4o-upstream',
  model_version: 'v2',
  entry_protocol: 'openai_chat',
  protocol: 'openai_responses',
  provider_id: 'provider-1',
  provider_code: 'openai',
  provider_name: 'OpenAI',
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  trace_id: 'trace-038',
  upstream_request_id: 'up-req-038',
  error_class: 'upstream_unavailable',
  http_status: 502,
  upstream_error: { raw_excerpt: 'upstream boom' },
  requested_at: '2026-12-27T01:00:00Z',
  completed_at: '2026-12-27T01:00:01Z',
  stream: true,
  attempt_count: 1,
  queue_ms: 15,
  ttft_ms: 110,
  upstream_ttft_ms: 90,
  duration_ms: 900,
  upstream_duration_ms: 850,
  output_tps: 88.5,
  gateway_node: 'gw-node-1',
  inflight_at_start: 3,
  perf: { attempts: 1 },
  quantity_micro: 400_000_000,
  unit: 'token',
  level_key: 'default',
  unit_price_micro: 2_500_000,
  per_units: 1_000_000,
  time_rule_key: 'night',
  time_multiplier_bp: 8000,
  group_multiplier_bp: 12000,
  pricing_currency: 'USD',
  amount_pricing_micro: 1_000_000,
  fx_rate_id: 'fx-rate-1',
  fx_market_rate: 7.1,
  fx_effective_rate: 7.242,
  fx_markup_bp: 200,
  fx_source: 'provider',
  fx_fetched_at: '2026-12-27T00:59:00Z',
  amount_market_cny_micro: 7_100_000,
  amount_cny_micro: 7_242_000,
  fx_cost_cny_micro: 7_100_000,
  cost_amount_pricing_micro: 500_000,
  cost_fx_rate: 7.1,
  cost_amount_cny_micro: 3_550_000,
  mapping_miss: true,
  snapshot: { level: 'default' },
  created_at: '2026-12-27T01:00:01Z'
};

const successItem: UsageRequestItemDetail = {
  ...item,
  item_code: 'request',
  unit: 'request',
  level_key: 'standard',
  quantity_micro: 1_000_000,
  unit_price_micro: 50_000,
  per_units: 1,
  time_rule_key: 'day',
  time_multiplier_bp: 10000,
  group_multiplier_bp: 10000,
  pricing_currency: 'CNY',
  amount_pricing_micro: 50_000,
  fx_rate_id: null,
  fx_market_rate: 1,
  fx_effective_rate: 1,
  fx_markup_bp: 0,
  fx_source: '',
  fx_fetched_at: null,
  amount_market_cny_micro: 50_000,
  amount_cny_micro: 50_000,
  fx_cost_cny_micro: 0,
  cost_amount_pricing_micro: 20_000,
  cost_fx_rate: 1,
  cost_amount_cny_micro: 20_000,
  mapping_miss: false,
  error_class: null,
  http_status: 200,
  upstream_error: {},
  snapshot: {},
  created_at: '2026-12-27T01:00:02Z'
};

const attempt: UsageAttemptItem = {
  attempt_index: 1,
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  upstream_model: 'gpt-4o-upstream',
  status: 'error',
  error_class: 'upstream_unavailable',
  http_status: 502,
  prompt_tokens: 450,
  completion_tokens: 0,
  cached_input_tokens: 0,
  cache_write_tokens: 0,
  reasoning_tokens: 0,
  total_tokens: 450,
  cost_micro: 0,
  upstream_cost_micro: 0,
  ttft_ms: 110,
  upstream_ttft_ms: 90,
  queue_ms: 15,
  duration_ms: 900,
  error_message: 'upstream timeout',
  raw_usage: {},
  perf: { connect_ms: 20 },
  created_at: '2026-12-27T01:00:01Z'
};

const detail: UsageRequestDetail = {
  ...requestItem,
  price_snapshot: { revision: 42 },
  raw_usage: { prompt_tokens: 450 },
  trace_id: 'trace-038',
  upstream_model: 'gpt-4o-upstream-main',
  provider_id: 'provider-1',
  provider_code: 'openai',
  upstream_request_id: 'up-req-038',
  upstream_ttft_ms: 90,
  queue_ms: 15,
  gateway_node: 'gw-node-1',
  inflight_at_start: 3,
  perf: { attempts: 1, retries: 0, dropped_fields: ['stop', 'top_k'] },
  dropped_fields: ['stop', 'top_k', 'stop'],
  config_revision: 42,
  pricing_currency: 'USD',
  fx_market_rate: 7.1,
  fx_effective_rate: 7.242,
  fx_markup_bp: 200,
  fx_source: 'provider',
  fx_fetched_at: '2026-12-27T00:59:00Z',
  entry_protocol: 'openai_chat',
  protocol: 'openai_responses',
  client_ip: '203.0.113.9',
  user_agent: 'codex_cli_rs/0.1',
  model_version: 'v2',
  version_id: 'version-038',
  attempts: [attempt],
  items: [item, successItem]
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

it('请求详情抽屉展示扣费明细、链路与错误、性能及上游尝试扩展字段', async () => {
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
      if (url === '/api/admin/v1/usage/requests/req-038') {
        return jsonResponse(detail);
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
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);

  renderAdmin('/usage-logs');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '详情' }));
  expect(await screen.findByText('扣费明细')).toBeInTheDocument();
  // 新版调用详情布局：标题/状态摘要卡/耗时条/两列分组信息。
  expect(screen.getByText('调用详情')).toBeInTheDocument();
  expect(screen.getByText('调用方')).toBeInTheDocument();
  expect(screen.getByText('Token 与费用')).toBeInTheDocument();
  expect(screen.getByText('链路追踪')).toBeInTheDocument();
  expect(screen.getByText('模型与路由')).toBeInTheDocument();
  expect(screen.getByText('计费参数')).toBeInTheDocument();
  expect(screen.getAllByText('耗时').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('错误信息').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('HTTP 502').length).toBeGreaterThanOrEqual(1);
  // 结构化错误面板：正文提取 detail，元数据展示错误码/请求 ID，原始 JSON 收进折叠区。
  expect(
    screen.getByText(
      "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."
    )
  ).toBeInTheDocument();
  expect(screen.getByText('GW_REQUEST_INVALID')).toBeInTheDocument();
  expect(screen.getByText('err-req-038')).toBeInTheDocument();
  expect(screen.getByText('查看原始错误')).toBeInTheDocument();
  expect(screen.getByText('查看上游响应')).toBeInTheDocument();
  expect(
    document.querySelector('.usage-detail-error__message')?.textContent
  ).toBe(
    "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."
  );
  expect(screen.getByText('203.0.113.9')).toBeInTheDocument();
  expect(screen.getByText('codex_cli_rs/0.1')).toBeInTheDocument();
  expect(screen.getAllByText('¥7.242').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('¥3.55').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('900ms').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('110ms').length).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('排队 15ms')).toBeInTheDocument();
  expect(screen.getByText('等待首字 95ms')).toBeInTheDocument();
  expect(screen.getByText('首字后耗时 790ms')).toBeInTheDocument();
  expect(screen.getByText('/v1/chat/completions')).toBeInTheDocument();
  // 协议转换忽略字段以 chips 展示在「模型与路由」中并去重。
  expect(screen.getByText('已忽略字段')).toBeInTheDocument();
  expect(screen.getAllByText('stop')).toHaveLength(1);
  expect(screen.getByText('top_k')).toBeInTheDocument();
  expect(screen.getByText('渠道返回')).toBeInTheDocument();
  expect(screen.getAllByText('时间规则').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('汇率').length).toBeGreaterThanOrEqual(2);

  // 扣费明细表：计量项、数量、单位、档位、单价与金额/汇率/倍率/mapping_miss/错误。
  expect(screen.getAllByText('text_input').length).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('400')).toBeInTheDocument();
  expect(screen.getByText('token')).toBeInTheDocument();
  expect(screen.getByText('default')).toBeInTheDocument();
  expect(screen.getAllByText('2.5 / 1,000,000 token').length).toBeGreaterThanOrEqual(1);
  // 计费参数展示全部计费项单价，而不是只取第一条。
  expect(
    screen.getAllByText('USD 2.5 / 1,000,000 token').length
  ).toBeGreaterThanOrEqual(1);
  expect(
    screen.getAllByText('CNY 0.05 / 1 request').length
  ).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('USD 1')).toBeInTheDocument();
  expect(screen.getAllByText('7.1').length).toBeGreaterThanOrEqual(2);
  expect(screen.getAllByText('7.242').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('3.55').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('night · 0.8×').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('1.2×').length).toBeGreaterThanOrEqual(1);
  // 夹具未配置缓存计费项：缓存命中/缓存写入行与摘要提示都不展示。
  expect(
    document.querySelector('.ant-drawer-content')?.textContent
  ).not.toContain('缓存命中');
  expect(
    document.querySelector('.ant-drawer-content')?.textContent
  ).not.toContain('缓存写入');
  expect(
    document.querySelector('.ant-drawer-content')?.textContent
  ).not.toContain('推理');
  expect(
    screen.getByText(
      'USD→CNY 市场 7.1 / 生效 7.242 / 加价 200 bp (provider)'
    )
  ).toBeInTheDocument();
  expect(screen.getByText('mapping_miss')).toBeInTheDocument();
  expect(
    screen.getByText(
      'upstream_unavailable · HTTP 502 · {"raw_excerpt":"upstream boom"}'
    )
  ).toBeInTheDocument();
  // BUG-084：成功行（2xx、无 error_class、空 upstream_error）错误列为 —，不显示 HTTP 200。
  expect(screen.queryByText(/HTTP 200/)).not.toBeInTheDocument();
  expect(document.body.textContent).not.toContain('HTTP 200');
  const successRow = screen
    .getAllByText('request')
    .map((node) => node.closest('tr'))
    .find((row): row is HTMLTableRowElement => row !== null);
  if (!successRow) {
    throw new Error('success item row missing');
  }
  const successCells = successRow.querySelectorAll('td');
  expect(successCells[successCells.length - 1].textContent).toBe('—');

  // 链路与错误。
  expect(screen.getByText('trace-038')).toBeInTheDocument();
  expect(screen.getByText('up-req-038')).toBeInTheDocument();
  expect(screen.getByText('version-038')).toBeInTheDocument();
  expect(screen.getByText('openai_chat')).toBeInTheDocument();
  expect(screen.getByText('openai_responses')).toBeInTheDocument();
  expect(document.body.textContent).toContain('"raw_excerpt": "upstream boom"');

  // 性能与尝试扩展。
  expect(screen.getByText('gw-node-1')).toBeInTheDocument();
  expect(screen.getByText('850ms')).toBeInTheDocument();
  expect(screen.getAllByText('88.5 tok/s').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('尝试性能').length).toBeGreaterThan(0);
  expect(screen.getByText('upstream timeout')).toBeInTheDocument();
  expect(
    screen.getAllByTitle('{"connect_ms":20}').length
  ).toBeGreaterThan(0);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();

  const drawerClose = document.querySelector<HTMLButtonElement>(
    '.ant-drawer-close'
  );
  if (!drawerClose) {
    throw new Error('drawer close button missing');
  }
  fireEvent.click(drawerClose);
  await waitFor(() =>
    expect(screen.queryByText('扣费明细')).not.toBeInTheDocument()
  );
}, 60000);
