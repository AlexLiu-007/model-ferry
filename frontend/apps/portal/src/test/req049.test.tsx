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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-049' }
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

const makeModel = (overrides: Partial<PortalModel> = {}): PortalModel => ({
  id: 'alias-1',
  name: 'gpt-4o',
  owned_by: 'OpenAI',
  provider_id: 'prov-openai',
  provider_name: 'OpenAI 官方',
  protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
  description: '通用多模态模型',
  input_modalities: ['text', 'image'],
  output_modalities: ['text'],
  supports_structured_output: true,
  supports_tools: true,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: true,
  reasoning_efforts: ['high', 'low', 'max'],
  ...overrides
});

const openaiModel = makeModel();
const anthropicModel = makeModel({
  id: 'alias-2',
  name: 'claude-3.5',
  owned_by: 'Anthropic',
  provider_id: 'prov-anthropic',
  provider_name: 'Anthropic',
  protocols: ['gemini_generate_content'],
  description: '长上下文模型',
  input_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: 200000,
  max_output_tokens: 4096,
  thinking_enabled: false,
  reasoning_efforts: ['medium']
});

const setupModelsBackend = (models: PortalModel[]): string[] => {
  const modelRequests: string[] = [];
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
      if (
        url === '/api/portal/v1/models' ||
        url.startsWith('/api/portal/v1/models?')
      ) {
        modelRequests.push(url);
        const parsed = new URL(url, 'http://portal.test');
        const providerId = parsed.searchParams.get('provider_id');
        const items = providerId
          ? models.filter((model) => model.provider_id === providerId)
          : models;
        return jsonResponse({ items });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  return modelRequests;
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

const getCard = (modelName: string): HTMLElement => {
  const card = screen.getByText(modelName).closest('.ant-card');
  if (!(card instanceof HTMLElement)) {
    throw new Error(`未找到模型 ${modelName} 的卡片`);
  }
  return card;
};

it('卡片展示供应商与支持协议，点击卡片供应商与筛选栏联动且不打开抽屉，再次点击或清除恢复全部', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const modelRequests = setupModelsBackend([openaiModel, anthropicModel]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  const providerGroup = screen.getByRole('group', { name: '供应商' });
  const openaiPill = within(providerGroup).getByRole('button', {
    name: 'OpenAI 官方'
  });
  const anthropicPill = within(providerGroup).getByRole('button', {
    name: 'Anthropic'
  });
  expect(openaiPill).toHaveAttribute('aria-pressed', 'false');
  expect(anthropicPill).toHaveAttribute('aria-pressed', 'false');
  expect(
    within(providerGroup).getByRole('button', { name: '全部' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect(screen.getAllByText('输入')).toHaveLength(2);
  expect(screen.getAllByText('输出')).toHaveLength(2);
  expect(screen.getAllByText('上下文')).toHaveLength(3);
  expect(screen.getAllByText('支持协议')).toHaveLength(2);
  expect(screen.getAllByText('OpenAI Chat').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('OpenAI Responses').length).toBeGreaterThanOrEqual(
    1
  );
  expect(
    screen.getAllByText('Anthropic Messages').length
  ).toBeGreaterThanOrEqual(1);
  expect(screen.getByText('Gemini generateContent')).toBeInTheDocument();
  expect(modelRequests).toEqual(['/api/portal/v1/models']);

  modelRequests.length = 0;
  fireEvent.click(
    within(getCard('gpt-4o')).getByRole('button', { name: 'OpenAI 官方' })
  );
  await waitFor(() => {
    expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  });
  expect(modelRequests).toEqual([]);
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('供应商：OpenAI 官方')).toBeInTheDocument();
  expect(openaiPill).toHaveAttribute('aria-pressed', 'true');
  expect(
    within(providerGroup).getByRole('button', { name: 'Anthropic' })
  ).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '清除筛选' })).toBeInTheDocument();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

  fireEvent.click(
    within(getCard('gpt-4o')).getByRole('button', { name: 'OpenAI 官方' })
  );
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  expect(openaiPill).toHaveAttribute('aria-pressed', 'false');
  expect(screen.queryByText('供应商：OpenAI 官方')).not.toBeInTheDocument();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

  fireEvent.click(
    within(getCard('gpt-4o')).getByRole('button', { name: 'OpenAI 官方' })
  );
  await waitFor(() => {
    expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  });
  fireEvent.click(screen.getByRole('button', { name: '清除筛选' }));
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  expect(screen.queryByText('供应商：OpenAI 官方')).not.toBeInTheDocument();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('点击卡片打开详情抽屉展示模型详情与三种官方协议 curl 示例，复制提示出现后可立即关闭抽屉', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  setupModelsBackend([openaiModel]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

  fireEvent.click(screen.getByText('gpt-4o'));
  const dialog = await screen.findByRole('dialog');
  const details = within(dialog);
  expect(details.getByText('模型详情 · gpt-4o')).toBeInTheDocument();
  expect(details.getByText('模型名称')).toBeInTheDocument();
  expect(details.getAllByText('gpt-4o').length).toBeGreaterThanOrEqual(1);
  expect(details.getByText('OpenAI 官方')).toBeInTheDocument();
  expect(details.getByText('通用多模态模型')).toBeInTheDocument();
  expect(details.getByText('输入模态')).toBeInTheDocument();
  expect(details.getByText('输出模态')).toBeInTheDocument();
  expect(details.getAllByText('文本').length).toBeGreaterThanOrEqual(2);
  expect(details.getByText('图片')).toBeInTheDocument();
  expect(details.getByText('结构化输出')).toBeInTheDocument();
  expect(details.getAllByText('支持')).toHaveLength(2);
  expect(details.getByText('工具')).toBeInTheDocument();
  expect(details.getByText('思考模式')).toBeInTheDocument();
  expect(details.getByText('开启')).toBeInTheDocument();
  expect(details.getByText('推理强度')).toBeInTheDocument();
  expect(details.getByText('low · high · max')).toBeInTheDocument();
  expect(details.getByText('最大上下文')).toBeInTheDocument();
  expect(details.getByText('最大输出')).toBeInTheDocument();
  expect(details.getByText('128k')).toBeInTheDocument();
  expect(details.getByText('8.2k')).toBeInTheDocument();

  expect(details.getByText('支持的协议')).toBeInTheDocument();
  expect(details.getByText('openai_chat')).toBeInTheDocument();
  expect(details.getByText('openai_responses')).toBeInTheDocument();
  expect(details.getByText('anthropic_messages')).toBeInTheDocument();
  expect(details.getByText('OpenAI Chat')).toBeInTheDocument();
  expect(details.getByText('OpenAI Responses')).toBeInTheDocument();
  expect(details.getByText('Anthropic Messages')).toBeInTheDocument();

  const codeBlocks = Array.from(dialog.querySelectorAll('code')).map(
    (node) => node.textContent ?? ''
  );
  expect(codeBlocks).toHaveLength(3);

  const chatCurl =
    codeBlocks.find((block) => block.includes('/v1/chat/completions')) ?? '';
  expect(chatCurl).toContain(
    'curl -X POST https://api.example.com/v1/chat/completions'
  );
  expect(chatCurl).toContain('-H "Authorization: Bearer sk-mf-..."');
  expect(chatCurl).toContain('"model":"gpt-4o"');

  const responsesCurl =
    codeBlocks.find((block) => block.includes('/v1/responses')) ?? '';
  expect(responsesCurl).toContain(
    'curl -X POST https://api.example.com/v1/responses'
  );
  expect(responsesCurl).toContain('-H "Authorization: Bearer sk-mf-..."');
  expect(responsesCurl).toContain('"model":"gpt-4o"');

  const anthropicCurl =
    codeBlocks.find((block) => block.includes('/v1/messages')) ?? '';
  expect(anthropicCurl).toContain(
    'curl -X POST https://api.example.com/v1/messages'
  );
  expect(anthropicCurl).toContain('-H "x-api-key: sk-mf-..."');
  expect(anthropicCurl).toContain('-H "anthropic-version: 2023-06-01"');
  expect(anthropicCurl).toContain('"model":"gpt-4o"');

  const copyButtons = details.getAllByRole('button', { name: '复制 curl' });
  expect(copyButtons).toHaveLength(3);
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockResolvedValue();
  const originalClipboard = navigator.clipboard;
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText }
  });
  try {
    fireEvent.click(copyButtons[0]);
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });
    expect(writeText.mock.calls[0][0]).toContain('/v1/chat/completions');
    expect(
      await screen.findByText('已复制 OpenAI Chat curl 示例')
    ).toBeInTheDocument();
    expect(
      document.querySelector('.ant-notification-bottomRight')
    ).not.toBeNull();
    await closeDrawer();
  } finally {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: originalClipboard
    });
  }

  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('卡片与详情抽屉支持复制模型名称且卡片复制不打开抽屉', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  setupModelsBackend([openaiModel]);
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
    expect(await screen.findByText('gpt-4o')).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole('button', { name: '复制模型名称 gpt-4o' })
    );
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith('gpt-4o');
    });
    expect(await screen.findByText('已复制模型名称')).toBeInTheDocument();
    expect(
      document.querySelector('.ant-notification-bottomRight')
    ).not.toBeNull();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    writeText.mockClear();
    fireEvent.click(screen.getByText('gpt-4o'));
    const dialog = await screen.findByRole('dialog');
    const details = within(dialog);
    expect(details.getByText('模型详情 · gpt-4o')).toBeInTheDocument();
    fireEvent.click(
      details.getByRole('button', { name: '复制模型名称 gpt-4o' })
    );
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith('gpt-4o');
    });
    await closeDrawer();
  } finally {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: originalClipboard
    });
  }
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('供应商筛选胶囊按 provider_id 去重展示全部供应商，选择切换仅显示对应模型且选项不消失', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const setupRequests = setupModelsBackend([
    openaiModel,
    anthropicModel,
    makeModel({
      id: 'alias-3',
      name: 'gpt-4o-mini',
      provider_id: 'prov-openai',
      provider_name: '',
      owned_by: '重复供应商'
    }),
    makeModel({
      id: 'alias-4',
      name: 'deepseek-r1',
      owned_by: 'DeepSeek',
      provider_id: 'prov-deepseek',
      provider_name: 'DeepSeek',
      description: '推理模型',
      protocols: ['openai_chat'],
      max_context_tokens: 64000
    }),
    makeModel({
      id: 'alias-5',
      name: 'fallback-model',
      owned_by: 'FallbackOrg',
      provider_id: 'prov-fallback',
      provider_name: '',
      description: '回退显示 owned_by',
      protocols: [],
      max_context_tokens: null
    })
  ]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  expect(screen.getByText('gpt-4o-mini')).toBeInTheDocument();
  expect(screen.getByText('deepseek-r1')).toBeInTheDocument();
  expect(screen.getByText('fallback-model')).toBeInTheDocument();

  const providerGroup = screen.getByRole('group', { name: '供应商' });
  expect(within(providerGroup).getAllByRole('button')).toHaveLength(5);
  expect(
    within(providerGroup).getAllByRole('button', { name: 'OpenAI 官方' })
  ).toHaveLength(1);
  expect(
    within(providerGroup).getByRole('button', { name: 'FallbackOrg' })
  ).toBeInTheDocument();

  fireEvent.click(
    within(providerGroup).getByRole('button', { name: 'DeepSeek' })
  );
  expect(screen.getByText('deepseek-r1')).toBeInTheDocument();
  expect(screen.queryByText('gpt-4o')).not.toBeInTheDocument();
  expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: 'DeepSeek' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect(
    within(providerGroup).getByRole('button', { name: 'OpenAI 官方' })
  ).toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: 'Anthropic' })
  ).toBeInTheDocument();
  expect(screen.getByText('供应商：DeepSeek')).toBeInTheDocument();

  fireEvent.click(
    within(providerGroup).getByRole('button', { name: 'Anthropic' })
  );
  expect(screen.getByText('claude-3.5')).toBeInTheDocument();
  expect(screen.queryByText('deepseek-r1')).not.toBeInTheDocument();
  expect(screen.queryByText('gpt-4o')).not.toBeInTheDocument();

  fireEvent.click(within(providerGroup).getByRole('button', { name: '全部' }));
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('claude-3.5')).toBeInTheDocument();
  expect(screen.getByText('deepseek-r1')).toBeInTheDocument();
  expect(screen.getByText('fallback-model')).toBeInTheDocument();
  expect(screen.queryByText('供应商：DeepSeek')).not.toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: '全部' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect(setupRequests).toEqual(['/api/portal/v1/models']);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('上下文筛选按 128000/256000/1000000 阈值过滤，等于阈值保留且 null/缺失不展示', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  setupModelsBackend([
    makeModel({ id: 'c-1', name: 'ctx-127999', max_context_tokens: 127999 }),
    makeModel({ id: 'c-2', name: 'ctx-128000', max_context_tokens: 128000 }),
    makeModel({ id: 'c-3', name: 'ctx-255999', max_context_tokens: 255999 }),
    makeModel({ id: 'c-4', name: 'ctx-256000', max_context_tokens: 256000 }),
    makeModel({ id: 'c-5', name: 'ctx-999999', max_context_tokens: 999999 }),
    makeModel({ id: 'c-6', name: 'ctx-1000000', max_context_tokens: 1000000 }),
    makeModel({ id: 'c-7', name: 'ctx-null', max_context_tokens: null }),
    makeModel({
      id: 'c-8',
      name: 'ctx-missing',
      max_context_tokens: undefined
    })
  ]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('ctx-127999')).toBeInTheDocument();
  expect(screen.getByText('ctx-null')).toBeInTheDocument();
  expect(screen.getByText('ctx-missing')).toBeInTheDocument();

  const contextGroup = screen.getByRole('group', { name: '上下文' });
  expect(within(contextGroup).getAllByRole('button')).toHaveLength(4);

  fireEvent.click(within(contextGroup).getByRole('button', { name: '≥128K' }));
  expect(screen.queryByText('ctx-127999')).not.toBeInTheDocument();
  expect(screen.queryByText('ctx-null')).not.toBeInTheDocument();
  expect(screen.queryByText('ctx-missing')).not.toBeInTheDocument();
  expect(screen.getByText('ctx-128000')).toBeInTheDocument();
  expect(screen.getByText('ctx-255999')).toBeInTheDocument();
  expect(screen.getByText('ctx-256000')).toBeInTheDocument();
  expect(screen.getByText('ctx-999999')).toBeInTheDocument();
  expect(screen.getByText('ctx-1000000')).toBeInTheDocument();
  expect(screen.getByText('上下文：≥128K')).toBeInTheDocument();

  fireEvent.click(within(contextGroup).getByRole('button', { name: '≥256K' }));
  expect(screen.queryByText('ctx-128000')).not.toBeInTheDocument();
  expect(screen.queryByText('ctx-255999')).not.toBeInTheDocument();
  expect(screen.getByText('ctx-256000')).toBeInTheDocument();
  expect(screen.getByText('ctx-999999')).toBeInTheDocument();
  expect(screen.getByText('ctx-1000000')).toBeInTheDocument();
  expect(screen.getByText('上下文：≥256K')).toBeInTheDocument();

  fireEvent.click(within(contextGroup).getByRole('button', { name: '≥1M' }));
  expect(screen.queryByText('ctx-256000')).not.toBeInTheDocument();
  expect(screen.queryByText('ctx-999999')).not.toBeInTheDocument();
  expect(screen.getByText('ctx-1000000')).toBeInTheDocument();
  expect(screen.getByText('上下文：≥1M')).toBeInTheDocument();

  fireEvent.click(within(contextGroup).getByRole('button', { name: '全部' }));
  expect(screen.getByText('ctx-127999')).toBeInTheDocument();
  expect(screen.getByText('ctx-null')).toBeInTheDocument();
  expect(screen.getByText('ctx-missing')).toBeInTheDocument();
  expect(screen.getByText('ctx-1000000')).toBeInTheDocument();
  expect(screen.queryByText('上下文：≥1M')).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('供应商与上下文组合筛选按 AND 生效，无结果展示空态并可清除筛选恢复全部', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  setupModelsBackend([
    openaiModel,
    makeModel({
      id: 'alias-long',
      name: 'gpt-4o-long',
      max_context_tokens: 1000000
    }),
    anthropicModel
  ]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('gpt-4o-long')).toBeInTheDocument();
  expect(screen.getByText('claude-3.5')).toBeInTheDocument();

  const providerGroup = screen.getByRole('group', { name: '供应商' });
  const contextGroup = screen.getByRole('group', { name: '上下文' });
  fireEvent.click(
    within(providerGroup).getByRole('button', { name: 'OpenAI 官方' })
  );
  fireEvent.click(within(contextGroup).getByRole('button', { name: '≥256K' }));
  expect(screen.getByText('gpt-4o-long')).toBeInTheDocument();
  expect(screen.queryByText('gpt-4o')).not.toBeInTheDocument();
  expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  expect(screen.getByText('供应商：OpenAI 官方')).toBeInTheDocument();
  expect(screen.getByText('上下文：≥256K')).toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: 'Anthropic' })
  ).toBeInTheDocument();

  fireEvent.click(
    within(providerGroup).getByRole('button', { name: 'Anthropic' })
  );
  fireEvent.click(within(contextGroup).getByRole('button', { name: '≥1M' }));
  expect(
    screen.getByText('没有符合筛选条件的模型')
  ).toBeInTheDocument();
  expect(screen.queryByText('gpt-4o-long')).not.toBeInTheDocument();
  expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  expect(screen.getByText('供应商：Anthropic')).toBeInTheDocument();
  expect(screen.getByText('上下文：≥1M')).toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: 'OpenAI 官方' })
  ).toBeInTheDocument();

  const emptyCard = screen
    .getByText('没有符合筛选条件的模型')
    .closest('.ant-card');
  if (!(emptyCard instanceof HTMLElement)) {
    throw new Error('未找到筛选空态卡片');
  }
  fireEvent.click(
    within(emptyCard).getByRole('button', { name: '清除筛选' })
  );
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('gpt-4o-long')).toBeInTheDocument();
  expect(screen.getByText('claude-3.5')).toBeInTheDocument();
  expect(
    screen.queryByText('没有符合筛选条件的模型')
  ).not.toBeInTheDocument();
  expect(screen.queryByText('当前筛选')).not.toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: '全部' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect(
    within(contextGroup).getByRole('button', { name: '全部' })
  ).toHaveAttribute('aria-pressed', 'true');
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('详情抽屉对未内置模板的协议提示待补充，对空协议展示空提示', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  setupModelsBackend([
    makeModel({
      id: 'alias-ark',
      name: 'ark-model',
      provider_id: 'prov-ark',
      provider_name: '火山方舟',
      protocols: ['ark_chat'],
      description: '方舟模型'
    }),
    makeModel({
      id: 'alias-empty',
      name: 'plain-model',
      provider_id: 'prov-none',
      provider_name: '内部供应商',
      protocols: [],
      description: '无协议模型'
    })
  ]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('ark-model')).toBeInTheDocument();
  expect(await screen.findByText('plain-model')).toBeInTheDocument();
  expect(screen.getByText('火山方舟 Chat')).toBeInTheDocument();

  fireEvent.click(screen.getByText('ark-model'));
  let dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByText('火山方舟 Chat')).toBeInTheDocument();
  expect(within(dialog).getByText('ark_chat')).toBeInTheDocument();
  expect(
    within(dialog).getByText('该协议请求示例待补充')
  ).toBeInTheDocument();
  expect(
    within(dialog).queryByRole('button', { name: '复制 curl' })
  ).not.toBeInTheDocument();

  await closeDrawer();
  fireEvent.click(screen.getByText('plain-model'));
  dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByText('暂无支持协议')).toBeInTheDocument();
  expect(
    within(dialog).queryByText('该协议请求示例待补充')
  ).not.toBeInTheDocument();
  expect(
    within(dialog).queryByRole('button', { name: '复制 curl' })
  ).not.toBeInTheDocument();

  await closeDrawer();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
