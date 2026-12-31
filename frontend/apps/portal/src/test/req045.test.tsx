import {
  configure,
  fireEvent,
  render,
  screen,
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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-045' }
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

const listedModel: PortalModel = {
  id: 'alias-1',
  name: 'gpt-4o',
  owned_by: 'OpenAI',
  provider_id: 'provider-openai',
  provider_name: 'OpenAI',
  protocols: ['openai_chat', 'openai_responses'],
  description: '通用多模态模型',
  input_modalities: ['text', 'image'],
  output_modalities: ['text'],
  supports_structured_output: true,
  supports_tools: true,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: true,
  reasoning_efforts: ['high', 'low', 'max'],
  pricing: {
    currency: 'CNY',
    default_level: 'default',
    input_per_million_micro: 2_000_000,
    output_per_million_micro: 10_000_000,
    starting: false,
    levels: [{ key: 'default', when: {} }],
    items: [
      {
        item_code: 'text_input',
        name: '文本输入',
        unit: 'token',
        per_units: 1_000_000,
        prices: { default: 2_000_000 }
      },
      {
        item_code: 'text_output',
        name: '文本输出',
        unit: 'token',
        per_units: 1_000_000,
        prices: { default: 10_000_000 }
      }
    ]
  }
};

const disabledModel: PortalModel = {
  id: 'alias-2',
  name: 'qwen-max',
  owned_by: 'Alibaba',
  provider_id: 'provider-alibaba',
  provider_name: 'Alibaba',
  protocols: ['openai_chat'],
  description: '关闭思考模式的模型',
  input_modalities: ['text'],
  output_modalities: ['text'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: 32768,
  max_output_tokens: 4096,
  thinking_enabled: false,
  reasoning_efforts: ['medium', 'max']
};

const meAndWallet = async (url: string): Promise<Response | null> => {
  if (url === '/api/portal/v1/auth/me') {
    return jsonResponse({
      user: member,
      tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
    });
  }
  if (url === '/api/portal/v1/wallet') {
    return jsonResponse({
      balance: 0,
      currency: 'CNY',
      updated_at: '2026-12-25T06:00:00Z'
    });
  }
  return null;
};

it('已登录访问 / 重定向仪表盘，个人中心菜单进入 /profile', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      const base = await meAndWallet(url);
      if (base) {
        return base;
      }
      if (url.startsWith('/api/portal/v1/usage/overview')) {
        return jsonResponse({
          requests: 0,
          success_count: 0,
          error_count: 0,
          canceled_count: 0,
          success_rate: 0,
          prompt_tokens: 0,
          completion_tokens: 0,
          cache_write_tokens: 0,
          cached_input_tokens: 0,
          total_tokens: 0,
          cost_micro: 0,
          avg_ttft_ms: 0,
          avg_duration_ms: 0,
          days: []
        });
      }
      if (url === '/api/portal/v1/usage/models') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/portal/v1/usage/requests?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/portal/v1/usage/report?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        return jsonResponse({ items: [], total: 1, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/');
  expect(
    await screen.findByRole('heading', { name: '仪表盘' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('menuitem', { name: '个人中心' }));
  expect(
    await screen.findByRole('heading', { name: '个人中心' })
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('模型广场展示已上架模型及能力信息，成员菜单含模型广场', async () => {
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      const base = await meAndWallet(url);
      if (base) {
        return base;
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: [listedModel, disabledModel] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(
    await screen.findByRole('heading', { name: '模型广场' })
  ).toBeInTheDocument();
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const providerGroup = screen.getByRole('group', { name: '供应商' });
  expect(
    within(providerGroup).getByRole('button', { name: 'OpenAI' })
  ).toBeInTheDocument();
  expect(
    within(providerGroup).getByRole('button', { name: 'Alibaba' })
  ).toBeInTheDocument();
  expect(screen.getByText('通用多模态模型')).toBeInTheDocument();
  expect(screen.getAllByText('输入')).toHaveLength(2);
  expect(screen.getAllByText('输出')).toHaveLength(2);
  expect(screen.getAllByText('→')).toHaveLength(2);
  expect(screen.getAllByText('文本').length).toBeGreaterThanOrEqual(2);
  expect(screen.getByText('图片')).toBeInTheDocument();
  expect(screen.getByText('工具')).toBeInTheDocument();
  expect(screen.getByText('结构化输出')).toBeInTheDocument();
  expect(screen.getByText('思考')).toBeInTheDocument();
  expect(screen.getAllByText('上下文')).toHaveLength(1);
  expect(screen.getByText('128k')).toBeInTheDocument();
  expect(screen.getByText('输入：¥2 / M Tokens')).toBeInTheDocument();
  expect(screen.getByText('输出：¥10 / M Tokens')).toBeInTheDocument();
  expect(await screen.findByText('qwen-max')).toBeInTheDocument();
  expect(screen.getByText('32.8k')).toBeInTheDocument();
  expect(screen.getByText('价格待配置')).toBeInTheDocument();
  const avatarColors = [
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
  expect(avatars).toHaveLength(2);
  for (const avatar of avatars) {
    expect(avatarColors).toContain(avatar.style.backgroundColor);
  }
  expect(screen.queryByText('最大输出')).not.toBeInTheDocument();
  expect(screen.queryByText('支持协议')).not.toBeInTheDocument();
  expect(screen.getAllByRole('button', { name: /查看详情/ })).toHaveLength(2);
  const menuLabels = screen
    .getAllByRole('menuitem')
    .map((item) => item.textContent?.trim());
  expect(menuLabels).toEqual([
    '仪表盘',
    '请求日志',
    '用量账单',
    '模型广场',
    'API Key',
    '个人中心'
  ]);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('模型广场无已上架模型时展示空态', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      const base = await meAndWallet(url);
      if (base) {
        return base;
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: [] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('暂无已上架模型')).toBeInTheDocument();
}, 60000);

it('模型广场加载失败展示错误态', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      const base = await meAndWallet(url);
      if (base) {
        return base;
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse(
          {
            error: {
              code: 'internal_error',
              message: '模型列表暂不可用',
              request_id: 'req-045-err'
            }
          },
          500
        );
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  renderPortal('/models');
  expect(await screen.findByText('模型列表暂不可用')).toBeInTheDocument();
  expect(
    screen.getByText('错误码：internal_error · 请求 ID：req-045-err')
  ).toBeInTheDocument();
}, 60000);
