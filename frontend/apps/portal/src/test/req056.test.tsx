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

const getCard = (modelName: string): HTMLElement => {
  const card = screen.getByText(modelName).closest('.ant-card');
  if (!(card instanceof HTMLElement)) {
    throw new Error(`未找到模型 ${modelName} 的卡片`);
  }
  return card;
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

it('未选 Key 且未粘贴直接复制保留 $API_KEY 并提示粘贴后自动替换，粘贴后复制成功替换为完整 Key', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const keyRequests: string[] = [];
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
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');
  const TEST_SECRET = 'sk-mf-default-path-secret-987654';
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
      await screen.findByText('已复制占位示例，粘贴完整 Key 后复制将自动替换')
    ).toBeInTheDocument();
    expect(keyRequests).toEqual([]);

    writeText.mockClear();
    fireEvent.change(details.getByLabelText('临时粘贴完整 API Key'), {
      target: { value: TEST_SECRET }
    });
    fireEvent.click(details.getByRole('button', { name: '复制 curl' }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });
    expect(writeText.mock.calls[0][0]).toContain(TEST_SECRET);
    expect(writeText.mock.calls[0][0]).not.toContain('$API_KEY');
    expect(
      await screen.findByText('已复制 OpenAI Chat curl 示例')
    ).toBeInTheDocument();
  } finally {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: originalClipboard
    });
  }
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
