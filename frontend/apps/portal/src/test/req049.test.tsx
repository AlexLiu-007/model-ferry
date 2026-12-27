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

it('卡片展示供应商与支持协议，点击供应商按 provider_id 筛选且不打开抽屉，再次点击或清除恢复全部', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  const modelRequests = setupModelsBackend([openaiModel, anthropicModel]);
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: 'OpenAI 官方' })
  ).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Anthropic' })).toBeInTheDocument();
  expect(screen.getAllByText('输入')).toHaveLength(2);
  expect(screen.getAllByText('输出')).toHaveLength(2);
  expect(screen.getAllByText('上下文')).toHaveLength(2);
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
  fireEvent.click(screen.getByRole('button', { name: 'OpenAI 官方' }));
  await waitFor(() => {
    expect(modelRequests).toEqual([
      '/api/portal/v1/models?provider_id=prov-openai'
    ]);
  });
  await waitFor(() => {
    expect(screen.queryByText('claude-3.5')).not.toBeInTheDocument();
  });
  expect(screen.getByText('gpt-4o')).toBeInTheDocument();
  expect(screen.getByText('供应商：OpenAI 官方')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: '清除筛选' })).toBeInTheDocument();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: 'OpenAI 官方' }));
  expect(await screen.findByText('claude-3.5')).toBeInTheDocument();
  expect(screen.queryByText('供应商：OpenAI 官方')).not.toBeInTheDocument();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: 'OpenAI 官方' }));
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
