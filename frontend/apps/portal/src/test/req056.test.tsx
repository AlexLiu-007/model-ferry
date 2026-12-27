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
import type { KeySummary } from '../api/keys';
import type { PortalModel } from '../api/models';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-056' }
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

const baseModel: PortalModel = {
  id: 'alias-base',
  name: 'base-model',
  owned_by: 'Acme',
  provider_id: 'prov-acme',
  provider_name: 'Acme',
  protocols: ['openai_chat'],
  description: '基础模型',
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: false,
  reasoning_efforts: []
};

const cnyModel: PortalModel = {
  ...baseModel,
  id: 'alias-cny',
  name: 'deepseek-flash',
  description: 'CNY 固定价模型',
  pricing: {
    currency: 'CNY',
    default_level: 'default',
    input_per_million_micro: 1_000_000,
    output_per_million_micro: 2_000_000,
    starting: false,
    levels: [{ key: 'default', when: {} }],
    items: [
      {
        item_code: 'text_input',
        name: '文本输入',
        unit: 'token',
        per_units: 1_000_000,
        prices: { default: 1_000_000 }
      },
      {
        item_code: 'text_output',
        name: '文本输出',
        unit: 'token',
        per_units: 1_000_000,
        prices: { default: 2_000_000 }
      }
    ]
  }
};

const usdModel: PortalModel = {
  ...baseModel,
  id: 'alias-usd',
  name: 'gpt-6-2-sol',
  protocols: ['anthropic_messages', 'openai_chat'],
  description: 'USD 多档位模型',
  thinking_enabled: true,
  reasoning_efforts: ['low', 'high'],
  pricing: {
    currency: 'USD',
    default_level: 'short-context',
    input_per_million_micro: 2_000_000,
    output_per_million_micro: 10_000_000,
    starting: true,
    levels: [
      { key: 'long-context', when: { context: '>272000' } },
      { key: 'short-context', when: {} }
    ],
    items: [
      {
        item_code: 'text_input',
        name: '文本输入',
        unit: 'token',
        per_units: 1_000_000,
        prices: { 'long-context': 4_000_000, 'short-context': 2_000_000 }
      },
      {
        item_code: 'text_output',
        name: '文本输出',
        unit: 'token',
        per_units: 1_000_000,
        prices: { 'long-context': 20_000_000, 'short-context': 10_000_000 }
      },
      {
        item_code: 'cache_read',
        name: '缓存读取',
        unit: 'token',
        per_units: 1_000_000,
        prices: { 'long-context': 500_000, 'short-context': 250_000 }
      },
      {
        item_code: 'image_input_count',
        name: '图片输入（按张）',
        unit: 'image',
        per_units: 1,
        prices: { 'long-context': 60_000, 'short-context': 30_000 }
      }
    ]
  }
};

const noPriceModel: PortalModel = {
  ...baseModel,
  id: 'alias-none',
  name: 'no-price-model',
  protocols: ['ark_chat'],
  pricing: null
};

const thinkingBadgeModel: PortalModel = {
  ...baseModel,
  id: 'alias-thinking',
  name: 'thinking-only-model',
  max_context_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['high'],
  pricing: null
};

const makeKey = (overrides: Partial<KeySummary> = {}): KeySummary => ({
  id: 'key-1',
  name: '生产 Key',
  key_prefix: 'sk-mf-abc123',
  status: 'active',
  approval_status: 'approved',
  reviewed_by: null,
  reviewed_at: null,
  created_by: 'u-member',
  created_by_name: 'Member',
  created_by_role: 'member',
  assigned_user_id: null,
  assigned_user_name: null,
  allowed_models: [],
  rpm_limit: null,
  tpm_limit: null,
  last_used_at: null,
  secret_available: true,
  created_at: '2026-12-26T00:00:00Z',
  updated_at: '2026-12-26T00:00:00Z',
  ...overrides
});

const scheduleModelPricing = {
  currency: 'CNY',
  default_level: 'default',
  input_per_million_micro: 1_000_000,
  output_per_million_micro: 2_000_000,
  starting: false,
  levels: [{ key: 'default', when: {} }],
  items: [
    {
      item_code: 'text_input',
      name: '文本输入',
      unit: 'token',
      per_units: 1_000_000,
      prices: { default: 1_000_000 }
    },
    {
      item_code: 'text_output',
      name: '文本输出',
      unit: 'token',
      per_units: 1_000_000,
      prices: { default: 2_000_000 }
    }
  ]
};

const scheduleModel: PortalModel = {
  ...cnyModel,
  id: 'alias-schedule',
  name: 'deepseek-schedule',
  description: '工作日高峰分时计价模型',
  pricing: {
    ...scheduleModelPricing,
    schedule: {
      name: 'DeepSeek 分时（工作日高峰）',
      description: '工作日高峰 2 倍，其余时段基础价',
      timezone: 'Asia/Shanghai',
      rules: [
        {
          key: 'peak-am',
          when: { days: 'mon-fri', time: ['09:00-12:00'] },
          multiplier_bp: 20000
        },
        {
          key: 'peak-pm',
          when: { days: 'mon-fri', time: ['14:00-18:00'] },
          multiplier_bp: 20000
        }
      ]
    }
  }
};

const scheduleBaseModel: PortalModel = {
  ...cnyModel,
  id: 'alias-schedule-base',
  name: 'deepseek-offpeak',
  description: '带无条件规则的模型',
  pricing: {
    ...scheduleModelPricing,
    schedule: {
      name: 'DeepSeek 分时（夜间优惠）',
      description: '夜间 0.5 倍',
      timezone: 'Asia/Shanghai',
      rules: [
        {
          key: 'night',
          when: { time: '22:00-06:00' },
          multiplier_bp: 5000,
          applies_to: 'sale'
        },
        {
          key: 'off-peak',
          when: {},
          multiplier_bp: 5000,
          applies_to: 'both'
        }
      ]
    }
  }
};

const getCard = (modelName: string): HTMLElement => {
  const card = screen.getByText(modelName).closest('.ant-card');
  if (!(card instanceof HTMLElement)) {
    throw new Error(`未找到模型 ${modelName} 的卡片`);
  }
  return card;
};

const holidayScheduleModel: PortalModel = {
  ...cnyModel,
  id: 'alias-holiday-schedule',
  name: 'deepseek-holiday',
  description: '节假日分时计价模型',
  pricing: {
    ...scheduleModelPricing,
    schedule: {
      name: '节假日分时',
      description: '节假日与非节假日差异',
      timezone: 'Asia/Shanghai',
      rules: [
        {
          key: 'holiday-only',
          when: { holiday: 'only' },
          multiplier_bp: 15000,
          applies_to: 'sale'
        },
        {
          key: 'weekday-nonholiday',
          when: {
            days: 'mon-fri',
            time: ['09:00-12:00'],
            holiday: 'exclude'
          },
          multiplier_bp: 20000
        },
        {
          key: 'nonholiday-only',
          when: { holiday: 'exclude' },
          multiplier_bp: 8000
        },
        {
          key: 'night-nonholiday',
          when: { time: '22:00-06:00', holiday: 'exclude' },
          multiplier_bp: 5000
        },
        {
          key: 'weekend-ignore-holiday',
          when: {
            days: 'sat-sun',
            time: '10:00-12:00',
            holiday: 'ignore'
          },
          multiplier_bp: 12000
        },
        {
          key: 'base',
          when: {},
          multiplier_bp: 10000
        }
      ]
    }
  }
};

const holidayOnlyModel: PortalModel = {
  ...cnyModel,
  id: 'alias-holiday-only',
  name: 'deepseek-holiday-only',
  description: '仅节假日规则模型',
  pricing: {
    ...scheduleModelPricing,
    schedule: {
      name: '仅节假日分时',
      description: '仅节假日 2 倍',
      timezone: 'Asia/Shanghai',
      rules: [
        {
          key: 'holiday-only',
          when: { holiday: 'only' },
          multiplier_bp: 20000
        }
      ]
    }
  }
};

const closeDrawer = async () => {
  const button = document.querySelector<HTMLButtonElement>('.ant-drawer-close');
  if (!button) {
    throw new Error('未找到详情抽屉关闭按钮');
  }
  fireEvent.click(button);
  await waitFor(() => {
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });
};

it('卡片展示 CNY/USD 默认档位价格与无价占位，查看详情打开抽屉展示各档位价格明细', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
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
          updated_at: '2026-12-26T06:00:00Z'
        });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({
          items: [cnyModel, usdModel, noPriceModel, thinkingBadgeModel]
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('deepseek-flash')).toBeInTheDocument();
  expect(screen.getByText('gpt-6-2-sol')).toBeInTheDocument();
  expect(screen.getByText('no-price-model')).toBeInTheDocument();
  expect(screen.getByText('thinking-only-model')).toBeInTheDocument();

  const cnyCard = within(getCard('deepseek-flash'));
  expect(cnyCard.getByText('输入：¥1 / M Tokens')).toBeInTheDocument();
  expect(cnyCard.getByText('输出：¥2 / M Tokens')).toBeInTheDocument();
  expect(cnyCard.getByText('128k')).toHaveAttribute(
    'title',
    '模型上下文长度'
  );

  const usdCard = within(getCard('gpt-6-2-sol'));
  expect(usdCard.getByText('输入：$2 / M Tokens')).toBeInTheDocument();
  expect(usdCard.getByText('输出：$10 / M Tokens')).toBeInTheDocument();
  expect(usdCard.queryByText(/起/)).not.toBeInTheDocument();

  const thinkingBadge = getCard('thinking-only-model').querySelector(
    '.model-plaza-card__badge'
  );
  expect(thinkingBadge).not.toBeNull();
  expect(thinkingBadge).toHaveTextContent('思考');
  expect(thinkingBadge).toHaveAttribute('title', '思考模式：开启');

  const noPriceCard = within(getCard('no-price-model'));
  expect(noPriceCard.getByText('价格待配置')).toBeInTheDocument();

  const blueAvatarColors = [
    '#2563eb',
    '#1d4ed8',
    '#0ea5e9',
    '#3b82f6',
    '#0284c7',
    'rgb(37, 99, 235)',
    'rgb(29, 78, 216)',
    'rgb(14, 165, 233)',
    'rgb(59, 130, 246)',
    'rgb(2, 132, 199)'
  ];
  const avatars = Array.from(
    document.querySelectorAll<HTMLElement>('.model-plaza-avatar')
  );
  expect(avatars.length).toBeGreaterThanOrEqual(4);
  for (const avatar of avatars) {
    expect(blueAvatarColors).toContain(avatar.style.backgroundColor);
  }

  fireEvent.click(
    usdCard.getByRole('button', { name: /查看详情/ })
  );
  const dialog = await screen.findByRole('dialog');
  const details = within(dialog);
  expect(details.getByText('模型详情 · gpt-6-2-sol')).toBeInTheDocument();
  expect(screen.queryByText('供应商：Acme')).not.toBeInTheDocument();
  expect(details.getByText('价格明细')).toBeInTheDocument();
  expect(details.getByText('币种：USD')).toBeInTheDocument();
  expect(
    details.getByRole('columnheader', { name: /long-context/ })
  ).toBeInTheDocument();
  expect(
    details.getByRole('columnheader', { name: /short-context/ })
  ).toBeInTheDocument();
  expect(details.getByText('默认')).toBeInTheDocument();

  const inputRow = details
    .getByText('text_input')
    .closest('tr') as HTMLElement;
  expect(within(inputRow).getByText('文本输入')).toBeInTheDocument();
  expect(within(inputRow).getByText('/ 1M tokens')).toBeInTheDocument();
  expect(within(inputRow).getByText('$4')).toBeInTheDocument();
  expect(within(inputRow).getByText('$2')).toBeInTheDocument();

  const outputRow = details
    .getByText('text_output')
    .closest('tr') as HTMLElement;
  expect(within(outputRow).getByText('$20')).toBeInTheDocument();
  expect(within(outputRow).getByText('$10')).toBeInTheDocument();

  const cacheRow = details
    .getByText('cache_read')
    .closest('tr') as HTMLElement;
  expect(within(cacheRow).getByText('缓存读取')).toBeInTheDocument();
  expect(within(cacheRow).getByText('$0.5')).toBeInTheDocument();
  expect(within(cacheRow).getByText('$0.25')).toBeInTheDocument();

  const imageRow = details
    .getByText('image_input_count')
    .closest('tr') as HTMLElement;
  expect(within(imageRow).getByText('/ 张')).toBeInTheDocument();
  expect(within(imageRow).getByText('$0.06')).toBeInTheDocument();
  expect(within(imageRow).getByText('$0.03')).toBeInTheDocument();

  expect(details.queryByText('分时规则')).not.toBeInTheDocument();
  expect(details.getByText('Rest API 调用示例')).toBeInTheDocument();
  expect(details.getByText('OpenAI Chat')).toBeInTheDocument();
  expect(
    dialog.querySelector('.model-plaza-curl code')?.textContent
  ).toContain('/v1/chat/completions');

  const closeButton =
    dialog.querySelector<HTMLButtonElement>('.ant-drawer-close');
  if (!closeButton) {
    throw new Error('未找到详情抽屉关闭按钮');
  }
  fireEvent.click(closeButton);
  await waitFor(() => {
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });
  fireEvent.click(screen.getByText('no-price-model'));
  const noPriceDialog = await screen.findByRole('dialog');
  const noPriceDetails = within(noPriceDialog);
  expect(noPriceDetails.getByText('暂无价格配置')).toBeInTheDocument();
  expect(noPriceDetails.getByText('火山方舟 Chat')).toBeInTheDocument();
  expect(
    noPriceDetails.getByText('该协议请求示例待补充')
  ).toBeInTheDocument();
  expect(
    noPriceDetails.queryByRole('button', { name: '复制 curl' })
  ).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('未选 Key 直接复制保留 $API_KEY 并提示选择 API Key；选择 Key 后复制自动替换为完整 Key', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const keyRequests: string[] = [];
  const secretRequests: string[] = [];
  const TEST_SECRET = 'sk-mf-default-path-secret-987654';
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
          updated_at: '2026-12-26T06:00:00Z'
        });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: [cnyModel] });
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        keyRequests.push(url);
        return jsonResponse({
          items: [makeKey()],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/portal/v1/keys/key-1/secret') {
        secretRequests.push(url);
        return jsonResponse({ id: 'key-1', key: TEST_SECRET });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockResolvedValue();
  const originalClipboard = navigator.clipboard;
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText }
  });
  try {
    renderPortal('/models');
    expect(await screen.findByText('deepseek-flash')).toBeInTheDocument();
    fireEvent.click(screen.getByText('deepseek-flash'));
    const dialog = await screen.findByRole('dialog');
    const details = within(dialog);

    fireEvent.click(details.getByRole('button', { name: '复制 curl' }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });
    expect(writeText.mock.calls[0][0]).toContain('$API_KEY');
    expect(writeText.mock.calls[0][0]).not.toContain(TEST_SECRET);
    expect(
      await screen.findByText('请先选择 API Key，已复制占位示例')
    ).toBeInTheDocument();
    expect(keyRequests).toEqual([]);

    fireEvent.mouseDown(details.getByRole('combobox', { name: 'API Key' }));
    await waitFor(() => {
      expect(keyRequests).toHaveLength(1);
    });
    fireEvent.click(await screen.findByText('生产 Key · sk-mf-abc123…'));
    await waitFor(() => {
      expect(secretRequests).toEqual(['/api/portal/v1/keys/key-1/secret']);
    });

    writeText.mockClear();
    fireEvent.click(details.getByRole('button', { name: '复制 curl' }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });
    expect(writeText.mock.calls[0][0]).toContain(TEST_SECRET);
    expect(writeText.mock.calls[0][0]).not.toContain('$API_KEY');
    expect(
      await screen.findByText('已复制 OpenAI Chat curl 示例')
    ).toBeInTheDocument();
    for (const storage of [window.localStorage, window.sessionStorage]) {
      for (let index = 0; index < storage.length; index += 1) {
        const key = storage.key(index);
        const value = key === null ? '' : storage.getItem(key) ?? '';
        expect(key ?? '').not.toContain(TEST_SECRET);
        expect(value).not.toContain(TEST_SECRET);
      }
    }
  } finally {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: originalClipboard
    });
  }
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('详情价格明细展示分时规则（名称/描述/时区/倍率与补充基础时段），无分时模型不显示', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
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
          updated_at: '2026-12-26T06:00:00Z'
        });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({
          items: [scheduleModel, scheduleBaseModel, cnyModel]
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('deepseek-schedule')).toBeInTheDocument();
  expect(screen.getByText('deepseek-offpeak')).toBeInTheDocument();
  expect(screen.getByText('deepseek-flash')).toBeInTheDocument();
  expect(
    within(getCard('deepseek-schedule')).getByText('分时计价')
  ).toBeInTheDocument();
  expect(
    within(getCard('deepseek-flash')).queryByText('分时计价')
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByText('deepseek-schedule'));
  const dialog = await screen.findByRole('dialog');
  const details = within(dialog);
  expect(details.getByText('分时规则')).toBeInTheDocument();
  expect(
    details.getByText('DeepSeek 分时（工作日高峰）')
  ).toBeInTheDocument();
  expect(
    details.getByText('工作日高峰 2 倍，其余时段基础价')
  ).toBeInTheDocument();
  expect(details.getByText('时区：Asia/Shanghai')).toBeInTheDocument();
  expect(
    details.getByText('周一至周五 09:00-12:00：2 倍')
  ).toBeInTheDocument();
  expect(
    details.getByText('周一至周五 14:00-18:00：2 倍')
  ).toBeInTheDocument();
  expect(details.getByText('其他时段：1 倍（基础价）')).toBeInTheDocument();
  await closeDrawer();

  fireEvent.click(screen.getByText('deepseek-offpeak'));
  const baseDialog = await screen.findByRole('dialog');
  const baseDetails = within(baseDialog);
  expect(baseDetails.getByText('分时规则')).toBeInTheDocument();
  expect(
    baseDetails.getByText('DeepSeek 分时（夜间优惠）')
  ).toBeInTheDocument();
  expect(baseDetails.getByText('时区：Asia/Shanghai')).toBeInTheDocument();
  expect(
    baseDetails.getByText('22:00-06:00：0.5 倍（仅售价）')
  ).toBeInTheDocument();
  expect(
    baseDetails.getByText('其他时段：0.5 倍（售价与成本）')
  ).toBeInTheDocument();
  expect(baseDetails.queryByText(/基础价/)).not.toBeInTheDocument();
  await closeDrawer();

  fireEvent.click(screen.getByText('deepseek-flash'));
  const plainDialog = await screen.findByRole('dialog');
  const plainDetails = within(plainDialog);
  expect(plainDetails.queryByText('分时规则')).not.toBeInTheDocument();
  expect(
    plainDetails.queryByText('时区：Asia/Shanghai')
  ).not.toBeInTheDocument();
  await closeDrawer();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('BUG-081 分时规则支持 holiday only/exclude 条件且不误判为其他时段', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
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
          updated_at: '2026-12-26T06:00:00Z'
        });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({
          items: [holidayScheduleModel, holidayOnlyModel, cnyModel]
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('deepseek-holiday')).toBeInTheDocument();
  expect(screen.getByText('deepseek-holiday-only')).toBeInTheDocument();
  expect(screen.getByText('deepseek-flash')).toBeInTheDocument();

  fireEvent.click(screen.getByText('deepseek-holiday'));
  const dialog = await screen.findByRole('dialog');
  const details = within(dialog);
  expect(details.getByText('分时规则')).toBeInTheDocument();
  expect(details.getByText('节假日分时')).toBeInTheDocument();
  expect(details.getByText('节假日与非节假日差异')).toBeInTheDocument();
  expect(details.getByText('时区：Asia/Shanghai')).toBeInTheDocument();
  expect(details.getByText('仅节假日：1.5 倍（仅售价）')).toBeInTheDocument();
  expect(
    details.getByText('周一至周五 09:00-12:00（非节假日）：2 倍')
  ).toBeInTheDocument();
  expect(details.getByText('非节假日：0.8 倍')).toBeInTheDocument();
  expect(
    details.getByText('22:00-06:00（非节假日）：0.5 倍')
  ).toBeInTheDocument();
  expect(
    details.getByText('周六至周日 10:00-12:00：1.2 倍')
  ).toBeInTheDocument();
  expect(details.getByText('其他时段：1 倍')).toBeInTheDocument();
  expect(details.queryByText('其他时段：1.5 倍（仅售价）')).not.toBeInTheDocument();
  expect(details.queryByText('其他时段：2 倍')).not.toBeInTheDocument();
  expect(details.queryByText(/基础价/)).not.toBeInTheDocument();
  await closeDrawer();

  fireEvent.click(screen.getByText('deepseek-holiday-only'));
  const onlyDialog = await screen.findByRole('dialog');
  const onlyDetails = within(onlyDialog);
  expect(onlyDetails.getByText('分时规则')).toBeInTheDocument();
  expect(onlyDetails.getByText('仅节假日分时')).toBeInTheDocument();
  expect(onlyDetails.getByText('仅节假日：2 倍')).toBeInTheDocument();
  expect(onlyDetails.getByText('其他时段：1 倍（基础价）')).toBeInTheDocument();
  expect(onlyDetails.queryByText('其他时段：2 倍')).not.toBeInTheDocument();
  await closeDrawer();

  fireEvent.click(screen.getByText('deepseek-flash'));
  const plainDialog = await screen.findByRole('dialog');
  expect(
    within(plainDialog).queryByText('分时规则')
  ).not.toBeInTheDocument();
  await closeDrawer();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
