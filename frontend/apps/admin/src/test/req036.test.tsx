import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import type { BillingPreviewResponse } from '../api/billing';
import type { ModelAliasSummary } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import { MemoryRouter } from 'react-router-dom';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';
import { AuthContext } from '../auth/AuthContext';
import { PriceConfigDrawer } from '../features/models/PriceConfigDrawer';
import { ModelsPage } from '../features/models/ModelsPage';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-036' }
  });

const alias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'openai',
  description: '',
  status: 'active',
  target_count: 1,
  is_listed: true,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const price: ModelPriceSummary = {
  id: 'price-1',
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  currency: 'USD',
  tier_scheme: {
    levels: [
      { key: 'long-context', when: { context: '>272000' } },
      { key: 'short-context', when: {} }
    ]
  },
  schedule_id: 'sched-1',
  schedule_name: 'DeepSeek 分时（工作日高峰）',
  schedule: {
    timezone: 'Asia/Shanghai',
    rules: [
      {
        key: 'peak',
        when: { days: 'mon-fri', time: '09:00-18:00' },
        multiplier_bp: 12000,
        applies_to: 'both'
      },
      { when: {}, multiplier_bp: 10000, applies_to: 'both' }
    ]
  },
  items: [
    {
      id: 'item-1',
      item_code: 'text_input',
      per_units: 1000000,
      prices: { 'long-context': 3000000, 'short-context': 1500000 },
      cost_prices: { 'long-context': 2000000, 'short-context': 1000000 },
      cost_mode: 'computed',
      cost_mapping: {},
      status: 'active'
    }
  ],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const previewResponse: BillingPreviewResponse = {
  protocol: 'anthropic_messages',
  charge: {
    alias_id: 'alias-1',
    pricing_currency: 'USD',
    total_pricing_micro: 3000000,
    fx: {
      market_rate: '7.0000000000',
      effective_rate: '7.1400000000',
      markup_bp: 200,
      rate_id: 'fx-1',
      source: 'manual',
      fetched_at: '2026-12-26T00:00:00Z'
    },
    charge_cny_micro: 21420000,
    cost_cny_micro: 7000000,
    margin_cny_micro: 14420000,
    flags: ['estimated'],
    level_key: 'short-context',
    schedule_rule_key: 'peak',
    lines: [
      {
        item_code: 'text_input',
        qty_micro: 2000000,
        unit: 'token',
        level_key: 'short-context',
        unit_price_micro: 1500000,
        per_units: 1000000,
        amount_pricing_micro: 3000000,
        cost_amount_pricing_micro: 1000000,
        time_rule_key: 'peak',
        time_multiplier_bp: 10000,
        group_multiplier_bp: 10000,
        mapping_miss: false,
        fx_rate_id: 'fx-1',
        fx_market_rate: '7.0000000000',
        fx_effective_rate: '7.1400000000',
        fx_markup_bp: 200,
        fx_source: 'manual',
        fx_fetched_at: '2026-12-26T00:00:00Z',
        amount_market_cny_micro: 21000000,
        amount_cny_micro: 21420000,
        fx_cost_cny_micro: 420000,
        cost_fx_rate: '7.0000000000',
        cost_amount_cny_micro: 7000000
      }
    ]
  },
  level_key: 'short-context',
  schedule_rule_key: 'peak',
  mapping_misses: ['text_output 未命中映射 usage.completion_tokens'],
  warnings: ['未提供 response，部分维度使用默认值']
};

const chooseOption = async (ariaLabel: string, optionTitle: string) => {
  fireEvent.mouseDown(screen.getByRole('combobox', { name: ariaLabel }));
  const options = await screen.findAllByTitle(optionTitle);
  const optionElements = options.filter((element) =>
    element.classList.contains('ant-select-item-option')
  );
  const visible = optionElements.filter(
    (element) => !element.closest('.ant-select-dropdown-hidden')
  );
  const option =
    visible[visible.length - 1] ??
    optionElements[optionElements.length - 1] ??
    options[0];
  fireEvent.click(option);
};

const chooseSearchOption = async (ariaLabel: string, optionTitle: string) => {
  const combobox = screen.getByRole('combobox', { name: ariaLabel });
  fireEvent.mouseDown(combobox);
  fireEvent.change(combobox, { target: { value: optionTitle } });
  const options = await screen.findAllByTitle(optionTitle);
  const option = options.filter((element) =>
    element.classList.contains('ant-select-item-option')
  );
  fireEvent.click(option[option.length - 1] ?? options[options.length - 1]);
};

const stubApi = (options: {
  previewRequests: unknown[];
  previewHandler: (
    body: unknown
  ) => Response | Promise<Response>;
}) => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({
          items: [
            {
              id: 'ver-1',
              alias_id: 'alias-1',
              version: 'v1',
              description: '',
              status: 'active',
              activated_at: '2026-12-25T01:00:00Z',
              route_count: 1,
              price_summary: { has_price: true, currency: 'USD', item_count: 1 },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/models/prices?')) {
        return jsonResponse({
          items: [price],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [alias],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url === '/api/admin/v1/billing-schedules' && method === 'GET') {
        return jsonResponse({
          items: [
            {
              id: 'sched-1',
              name: 'DeepSeek 分时（工作日高峰）',
              description: '',
              timezone: 'Asia/Shanghai',
              holiday_calendar: '',
              rules: price.schedule.rules ?? [],
              used_by_count: 1,
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url === '/api/admin/v1/billing/preview' && method === 'POST') {
        const body = JSON.parse(String(init?.body));
        options.previewRequests.push(body);
        return options.previewHandler(body);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
};

const renderPriceDrawer = () =>
  render(
    <AppProviders queryClient={createAppQueryClient()}>
      <PriceConfigDrawer alias={alias} onClose={() => undefined} />
    </AppProviders>
  );

const openPreviewDrawer = async () => {
  const trigger = await screen.findByRole('button', { name: '价格试算' });
  await waitFor(() => expect(trigger).not.toBeDisabled());
  fireEvent.click(trigger);
  const title = await screen.findByText('计费试算 · gpt-4o');
  const drawer = title.closest('.ant-drawer');
  if (!drawer) {
    throw new Error('preview drawer missing');
  }
  return drawer as HTMLElement;
};

it('价格配置抽屉试算提交 usage 并展示明细、合计、汇率与档位规则', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const previewRequests: unknown[] = [];
  stubApi({
    previewRequests,
    previewHandler: () => jsonResponse(previewResponse)
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();

  const usageInput = within(dialog).getByLabelText('usage JSON');
  expect((usageInput as HTMLTextAreaElement).value).toContain('prompt_tokens');

  fireEvent.change(usageInput, {
    target: { value: '{"prompt_tokens": 1000, "completion_tokens": 500}' }
  });
  fireEvent.change(within(dialog).getByLabelText('request JSON'), {
    target: { value: '{"stream": false}' }
  });
  fireEvent.change(within(dialog).getByLabelText('response JSON'), {
    target: { value: '{"width": 512}' }
  });
  await chooseOption('试算协议', 'Anthropic Messages');
  fireEvent.change(within(dialog).getByLabelText('requested_at'), {
    target: { value: '2026-12-26T10:00:00+08:00' }
  });
  fireEvent.click(
    within(dialog).getByRole('checkbox', {
      name: '使用 fx_override 覆盖汇率'
    })
  );
  fireEvent.change(within(dialog).getByLabelText('fx_override 市场汇率'), {
    target: { value: '7.1' }
  });
  fireEvent.change(within(dialog).getByLabelText('fx_override 加价 bp'), {
    target: { value: '200' }
  });

  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(1));
  expect(previewRequests[0]).toEqual({
    alias_id: 'alias-1',
    version_id: 'ver-1',
    usage: { prompt_tokens: 1000, completion_tokens: 500 },
    request: { stream: false },
    response: { width: 512 },
    protocol: 'anthropic_messages',
    requested_at: '2026-12-26T10:00:00+08:00',
    fx_override: { currency: 'USD', market_rate: 7.1, markup_bp: 200 }
  });
  expect(previewRequests[0]).not.toHaveProperty('provider_id');
  expect(
    within(dialog).getByText('Anthropic Messages（anthropic_messages）')
  ).toBeInTheDocument();

  const lineRow = (await within(dialog).findByText('text_input')).closest('tr');
  if (!lineRow) {
    throw new Error('preview line row missing');
  }
  expect(within(lineRow).getByText('token')).toBeInTheDocument();
  expect(within(lineRow).getByText('2')).toBeInTheDocument();
  expect(within(lineRow).getByText('short-context')).toBeInTheDocument();
  expect(
    within(lineRow).getByText('1500000 / 1000000')
  ).toBeInTheDocument();
  expect(within(lineRow).getByText('3.00')).toBeInTheDocument();
  expect(within(lineRow).getByText('21.00')).toBeInTheDocument();
  expect(within(lineRow).getByText('21.42')).toBeInTheDocument();
  expect(within(lineRow).getByText('0.42')).toBeInTheDocument();
  expect(within(lineRow).getByText('7.00')).toBeInTheDocument();
  expect(within(lineRow).getByText('否')).toBeInTheDocument();

  expect(within(dialog).getByText('USD 3.00')).toBeInTheDocument();
  expect(within(dialog).getAllByText('21.00').length).toBeGreaterThanOrEqual(2);
  expect(within(dialog).getAllByText('21.42').length).toBeGreaterThanOrEqual(2);
  expect(within(dialog).getAllByText('7.00').length).toBeGreaterThanOrEqual(2);
  expect(within(dialog).getByText('14.42')).toBeInTheDocument();
  expect(
    within(dialog).getByText('市场 7 · 有效 7.14 · 加价 200 bp')
  ).toBeInTheDocument();
  expect(
    within(dialog).getAllByText('short-context').length
  ).toBeGreaterThanOrEqual(2);
  expect(within(dialog).getByText('peak')).toBeInTheDocument();
  expect(within(dialog).getByText('estimated（预估）')).toBeInTheDocument();
  expect(
    within(dialog).getByText('text_output 未命中映射 usage.completion_tokens')
  ).toBeInTheDocument();
  expect(
    within(dialog).getByText('未提供 response，部分维度使用默认值')
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('试算切换 OpenAI Responses 自动填入该协议 usage 示例并提交 Responses 格式', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const previewRequests: unknown[] = [];
  const baseCharge = previewResponse.charge;
  if (!baseCharge) {
    throw new Error('fixture charge missing');
  }
  const responsesPreviewResponse: BillingPreviewResponse = {
    ...previewResponse,
    protocol: 'openai_responses',
    mapping_misses: [],
    warnings: [],
    charge: { ...baseCharge, flags: [] }
  };
  stubApi({
    previewRequests,
    previewHandler: () => jsonResponse(responsesPreviewResponse)
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();
  await chooseOption('试算协议', 'OpenAI Responses');

  const usageInput = within(dialog).getByLabelText(
    'usage JSON'
  ) as HTMLTextAreaElement;
  await waitFor(() => expect(usageInput.value).toContain('input_tokens'));
  expect(usageInput.value).toContain('output_tokens');
  expect(usageInput.value).toContain('cache_write_tokens_details');
  expect(usageInput.value).not.toContain('prompt_tokens');

  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(1));
  expect(previewRequests[0]).toEqual({
    alias_id: 'alias-1',
    version_id: 'ver-1',
    protocol: 'openai_responses',
    usage: {
      input_tokens: 1000,
      output_tokens: 500,
      input_tokens_details: {
        cached_tokens: 100,
        cache_write_tokens: 200,
        cache_write_tokens_details: {
          ttl_30m_tokens: 150,
          ttl_12h_tokens: 50
        }
      },
      output_tokens_details: { reasoning_tokens: 100 }
    }
  });
  expect(
    await within(dialog).findByText('OpenAI Responses（openai_responses）')
  ).toBeInTheDocument();
  expect(
    within(dialog).queryByText('映射缺失（mapping_misses）')
  ).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

const vendorProtocolCases = [
  {
    protocol: 'openai_realtime',
    label: 'OpenAI Realtime',
    usage: {
      input_tokens: 1000,
      output_tokens: 500,
      input_tokens_details: {
        cached_tokens: 100,
        cache_write_tokens: 200,
        cache_write_tokens_details: {
          ttl_30m_tokens: 150,
          ttl_12h_tokens: 50
        }
      },
      output_tokens_details: { reasoning_tokens: 100 }
    }
  },
  {
    protocol: 'moonshot_messages',
    label: 'Kimi Messages',
    usage: {
      input_tokens: 1000,
      output_tokens: 500,
      cache_read_input_tokens: 100,
      cache_creation: {
        ephemeral_5m_input_tokens: 150,
        ephemeral_1h_input_tokens: 50
      },
      output_tokens_details: { thinking_tokens: 100 }
    }
  },
  {
    protocol: 'minimax_messages',
    label: 'MiniMax Messages',
    usage: {
      input_tokens: 1000,
      output_tokens: 500,
      cache_read_input_tokens: 100,
      cache_creation: {
        ephemeral_5m_input_tokens: 150,
        ephemeral_1h_input_tokens: 50
      },
      output_tokens_details: { thinking_tokens: 100 }
    }
  },
  {
    protocol: 'ark_images',
    label: 'Seedream 图片',
    usage: {
      input_tokens: 1000,
      input_tokens_details: { image_tokens: 200 },
      output_tokens: 500
    }
  },
  {
    protocol: 'ark_video',
    label: '视频',
    usage: {
      promptTokenCount: 1000,
      cachedContentTokenCount: 100,
      candidatesTokenCount: 500,
      thoughtsTokenCount: 100
    }
  },
  {
    protocol: 'deepseek_chat',
    label: 'DeepSeek Chat',
    usage: {
      prompt_tokens: 1000,
      completion_tokens: 500
    }
  }
];

it.each(vendorProtocolCases)(
  '试算选择厂商协议 $protocol（$label）自动填入对应标准 usage 模板并提交',
  async ({ protocol, label, usage }) => {
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const previewRequests: unknown[] = [];
    stubApi({
      previewRequests,
      previewHandler: () => jsonResponse(previewResponse)
    });

    renderPriceDrawer();
    const dialog = await openPreviewDrawer();
    const usageInput = within(dialog).getByLabelText(
      'usage JSON'
    ) as HTMLTextAreaElement;

    await chooseSearchOption('试算协议', label);
    await waitFor(() => expect(JSON.parse(usageInput.value)).toEqual(usage));
    if (protocol === 'deepseek_chat') {
      expect(usageInput.value).toContain('prompt_tokens');
    } else {
      expect(usageInput.value).not.toContain('prompt_tokens');
    }

    fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));
    await waitFor(() => expect(previewRequests).toHaveLength(1));
    expect(previewRequests[0]).toEqual({
      alias_id: 'alias-1',
      version_id: 'ver-1',
      protocol,
      usage
    });
    expect(errorSpy).not.toHaveBeenCalled();
    errorSpy.mockRestore();
  },
  60000
);

it('试算手工编辑 usage 后切换协议不覆盖，填入示例重置为当前协议模板', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const previewRequests: unknown[] = [];
  stubApi({
    previewRequests,
    previewHandler: () => jsonResponse(previewResponse)
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();
  const usageInput = within(dialog).getByLabelText(
    'usage JSON'
  ) as HTMLTextAreaElement;
  const customUsage = '{"prompt_tokens": 1200, "completion_tokens": 300}';
  fireEvent.change(usageInput, { target: { value: customUsage } });

  await chooseOption('试算协议', 'OpenAI Responses');
  expect(usageInput.value).toBe(customUsage);
  await chooseOption('试算协议', 'Anthropic Messages');
  expect(usageInput.value).toBe(customUsage);

  fireEvent.click(within(dialog).getByRole('button', { name: '填入示例' }));
  await waitFor(() => {
    expect(JSON.parse(usageInput.value)).toMatchObject({
      input_tokens: 1000,
      output_tokens: 500,
      cache_read_input_tokens: 100,
      cache_creation: {
        ephemeral_5m_input_tokens: 150,
        ephemeral_1h_input_tokens: 50
      },
      output_tokens_details: { thinking_tokens: 100 }
    });
  });

  await chooseOption('试算协议', 'Gemini generateContent');
  await waitFor(() => expect(usageInput.value).toContain('promptTokenCount'));
  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(1));
  expect(previewRequests[0]).toMatchObject({
    alias_id: 'alias-1',
    version_id: 'ver-1',
    protocol: 'gemini_generate_content',
    usage: {
      promptTokenCount: 1000,
      cachedContentTokenCount: 100,
      candidatesTokenCount: 500,
      thoughtsTokenCount: 100
    }
  });
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('试算小额金额按 micro 精度展示 0.001 与合计 0.002', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const previewRequests: unknown[] = [];
  const baseCharge = previewResponse.charge;
  if (!baseCharge) {
    throw new Error('fixture charge missing');
  }
  const baseLine = baseCharge.lines[0];
  const subcentLine = {
    ...baseLine,
    level_key: 'short-context',
    unit_price_micro: 1_000_000,
    amount_pricing_micro: 1_000,
    amount_market_cny_micro: 1_000,
    amount_cny_micro: 1_000,
    fx_cost_cny_micro: 0,
    cost_amount_cny_micro: 0
  };
  const subcentResponse: BillingPreviewResponse = {
    ...previewResponse,
    charge: {
      ...baseCharge,
      pricing_currency: 'CNY',
      total_pricing_micro: 2_000,
      fx: {
        ...baseCharge.fx,
        market_rate: '1.0000000000',
        effective_rate: '1.0000000000',
        markup_bp: 0
      },
      charge_cny_micro: 2_000,
      cost_cny_micro: 0,
      margin_cny_micro: 2_000,
      lines: [
        subcentLine,
        {
          ...subcentLine,
          item_code: 'text_output'
        }
      ]
    }
  };
  stubApi({
    previewRequests,
    previewHandler: () => jsonResponse(subcentResponse)
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();
  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewRequests).toHaveLength(1));

  const inputRow = (await within(dialog).findByText('text_input')).closest('tr');
  const outputRow = (
    await within(dialog).findByText('text_output')
  ).closest('tr');
  if (!inputRow || !outputRow) {
    throw new Error('preview line rows missing');
  }
  expect(within(inputRow).getAllByText('0.001').length).toBeGreaterThanOrEqual(3);
  expect(within(inputRow).getByTitle('amount_pricing_micro: 1000')).toBeInTheDocument();
  expect(within(outputRow).getAllByText('0.001').length).toBeGreaterThanOrEqual(3);
  expect(within(dialog).getByText('CNY 0.002')).toBeInTheDocument();
  expect(within(dialog).getAllByText('0.002').length).toBeGreaterThanOrEqual(3);
  expect(within(dialog).getAllByText('0.00').length).toBeGreaterThanOrEqual(2);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('试算错误响应在抽屉内展示后端 message、错误码与请求 ID', async () => {
  const previewRequests: unknown[] = [];
  stubApi({
    previewRequests,
    previewHandler: () =>
      jsonResponse(
        {
          error: {
            code: 'fx_missing',
            message: '缺少 USD 汇率',
            request_id: 'req-036-err'
          }
        },
        400
      )
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();
  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));

  expect(await within(dialog).findByText('缺少 USD 汇率')).toBeInTheDocument();
  expect(
    within(dialog).getByText('错误码：fx_missing · 请求 ID：req-036-err')
  ).toBeInTheDocument();
  expect(previewRequests).toHaveLength(1);
}, 60000);

it('试算抽屉前端拦截非法 JSON 且不发送预览请求', async () => {
  const previewRequests: unknown[] = [];
  stubApi({
    previewRequests,
    previewHandler: () => jsonResponse(previewResponse)
  });

  renderPriceDrawer();
  const dialog = await openPreviewDrawer();

  fireEvent.change(within(dialog).getByLabelText('usage JSON'), {
    target: { value: '{"prompt_tokens": ' }
  });
  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));

  expect(
    await within(dialog).findByText('usage JSON 格式不正确')
  ).toBeInTheDocument();
  expect(previewRequests).toHaveLength(0);

  fireEvent.change(within(dialog).getByLabelText('usage JSON'), {
    target: { value: '{"prompt_tokens": 1000}' }
  });
  fireEvent.change(within(dialog).getByLabelText('request JSON'), {
    target: { value: '[1, 2]' }
  });
  fireEvent.click(within(dialog).getByRole('button', { name: /^开始试算$/ }));

  expect(
    await within(dialog).findByText('request 需为 JSON 对象')
  ).toBeInTheDocument();
  expect(previewRequests).toHaveLength(0);
}, 60000);

it('/models 移除独立模型折扣/计费项/用量映射 Tab 并直接展示模型列表', async () => {
  const adminUser = {
    id: 'admin-1',
    username: 'admin',
    email: 'admin@example.com',
    display_name: '平台管理员',
    role: 'admin',
    status: 'active',
    created_at: '2026-12-25T01:00:00Z'
  };
  stubApi({
    previewRequests: [],
    previewHandler: () => jsonResponse(previewResponse)
  });

  render(
    <MemoryRouter
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AuthContext.Provider
          value={{
            user: adminUser,
            initializing: false,
            login: async () => undefined,
            logout: async () => undefined
          }}
        >
          <ModelsPage />
        </AuthContext.Provider>
      </AppProviders>
    </MemoryRouter>
  );

  expect(
    await screen.findByRole('button', { name: '新建模型别名' })
  ).toBeInTheDocument();
  expect(screen.queryAllByRole('tab')).toHaveLength(0);
  expect(
    screen.queryByRole('tab', { name: '模型折扣' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '用量映射' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '用量字段映射' })
  ).not.toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '模型路由' })).not.toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '价格' })).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '租户折扣' })
  ).not.toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '租户分组' })).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '计费项' })
  ).not.toBeInTheDocument();
}, 60000);

it('/settings 无计费项 Tab 且 /billing-items 为独立页面', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-req036');
  const adminUser = {
    id: 'admin-1',
    username: 'admin',
    email: 'admin@example.com',
    display_name: '平台管理员',
    role: 'admin',
    status: 'active',
    created_at: '2026-12-25T01:00:00Z'
  };
  const billingItem = {
    id: 'bi-1',
    code: 'text_input',
    name: '文本输入',
    unit: 'token',
    category: 'input',
    description: '',
    status: 'active',
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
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
      if (url.startsWith('/api/admin/v1/usage/overview')) {
        return jsonResponse({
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
        });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  const settingsView = render(
    <MemoryRouter
      initialEntries={['/settings']}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  );

  expect(
    await screen.findByRole('heading', { name: '系统设置' })
  ).toBeInTheDocument();
  const tabs = await screen.findAllByRole('tab');
  expect(tabs.map((tab) => tab.textContent)).toEqual([
    '基础设置',
    '配置版本'
  ]);
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  for (const title of ['渠道与模型', '用量计费']) {
    const groupTitle = within(sidebar)
      .getByText(title)
      .closest<HTMLElement>('.ant-menu-submenu-title');
    if (groupTitle?.getAttribute('aria-expanded') === 'false') {
      fireEvent.click(groupTitle);
    }
  }
  expect(
    within(sidebar).getByRole('menuitem', { name: /供应商/ })
  ).toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '计费项' })).not.toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /计费项/ })
  ).toBeInTheDocument();
  settingsView.unmount();

  render(
    <MemoryRouter
      initialEntries={['/billing-items']}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  );
  expect(
    await screen.findByRole('heading', { name: '计费项' })
  ).toBeInTheDocument();
  expect(await screen.findByText('text_input')).toBeInTheDocument();
}, 60000);
