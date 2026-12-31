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
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { RouteTargetListItem } from '../api/route-targets';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-058' }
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

const baseAlias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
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
  thinking_enabled: false,
  reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channelA: ChannelSummary = {
  id: 'channel-a',
  name: 'channel-a',
  base_url: 'https://a.example.com/v1',
  protocol_base_urls: {},
  weight: 1,
  status: 'active',
  remark: '',
  key_count: 0,
  auth_config: {
    auth_type: 'bearer',
    auth_header_name: 'Authorization',
    auth_value_prefix: 'Bearer ',
    extra_headers: []
  },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const channelB: ChannelSummary = {
  ...channelA,
  id: 'channel-b',
  name: 'channel-b',
  base_url: 'https://b.example.com/v1'
};

const version = {
  id: 'ver-1',
  alias_id: 'alias-1',
  version: 'v1',
  description: '',
  status: 'active',
  activated_at: '2026-12-25T01:00:00Z',
  route_count: 1,
  price_summary: { has_price: false, currency: null, item_count: 0 },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const makeTarget = (
  overrides: Partial<RouteTargetListItem> & Pick<RouteTargetListItem, 'id'>
): RouteTargetListItem => ({
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  channel_id: 'channel-a',
  channel_name: 'channel-a',
  channel_base_url: 'https://a.example.com/v1',
  upstream_model: 'gpt-4o',
  protocols: ['openai_chat'],
  normalize_targets: {},
  priority: 100,
  weight: 1,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z',
  ...overrides
});

const chooseOption = async (ariaLabel: string, optionTitle: string) => {
  const combobox = screen.getByRole('combobox', { name: ariaLabel });
  if (combobox.getAttribute('aria-expanded') !== 'true') {
    fireEvent.mouseDown(combobox);
  }
  const options = await screen.findAllByTitle(optionTitle);
  const option =
    options.find(
      (element) =>
        element.classList.contains('ant-select-item-option') &&
        !element.closest('.ant-select-dropdown-hidden')
    ) ?? options[0];
  fireEvent.click(option);
};

const toggleMultiOption = async (ariaLabel: string, optionTitle: string) => {
  const combobox = screen.getByRole('combobox', { name: ariaLabel });
  if (combobox.getAttribute('aria-expanded') !== 'true') {
    fireEvent.mouseDown(combobox);
  }
  const options = await screen.findAllByTitle(optionTitle);
  const option =
    options.find(
      (element) =>
        element.classList.contains('ant-select-item-option') &&
        !element.closest('.ant-select-dropdown-hidden')
    ) ?? options[0];
  fireEvent.click(option);
  fireEvent.keyDown(combobox, { key: 'Escape' });
};

const selectedOptionTitle = (
  container: HTMLElement,
  ariaLabel: string
): string | null => {
  const combobox = within(container).getByRole('combobox', { name: ariaLabel });
  const select = combobox.closest('.ant-select');
  return (
    select?.querySelector('.ant-select-selection-item')?.getAttribute('title') ??
    null
  );
};

const stubBaseFetch = (
  body: (url: string, method: string, init?: RequestInit) => Response | undefined,
  alias: ModelAliasSummary = baseAlias
) =>
  vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/models?')) {
      return jsonResponse({
        items: [alias],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
      return jsonResponse({ items: [version] });
    }
    if (url.startsWith('/api/admin/v1/channels?')) {
      return jsonResponse({
        items: [channelA, channelB],
        total: 2,
        page: 1,
        page_size: 100
      });
    }
    const handled = body(url, method, init);
    if (handled) {
      return handled;
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });

it('创建多渠道路由抽屉实时展示透传/归一化预览并按行提交参数', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const postBodies: Record<string, unknown>[] = [];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        const items = ((body.targets ?? []) as Array<Record<string, unknown>>).map(
          (target, index) =>
            makeTarget({
              id: String(target.id ?? `target-${index + 1}`),
              channel_id: String(target.channel_id),
              upstream_model: String(target.upstream_model),
              priority: Number(target.priority),
              weight: Number(target.weight),
              protocols: target.protocols as string[]
            })
        );
        return jsonResponse({ items });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('新建模型路由')).toBeInTheDocument();
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );

  const row1 = within(dialog.getByTestId('route-target-channel-row-1'));
  expect(row1.getByLabelText('上游模型名')).toHaveValue('gpt-4o');
  expect(row1.getByLabelText('路由优先级')).toHaveValue('100');
  expect(row1.getByLabelText('路由权重')).toHaveValue('1');
  await chooseOption('路由渠道', 'channel-a（a.example.com）');
  await toggleMultiOption('上游协议', 'OpenAI Responses');

  const preview1 = within(dialog.getByTestId('route-target-preview-1'));
  expect(preview1.getByLabelText('OpenAI Chat 透传')).toBeInTheDocument();
  expect(preview1.getByLabelText('OpenAI Responses 透传')).toBeInTheDocument();
  expect(preview1.getByLabelText('Anthropic Messages 归一化')).toBeInTheDocument();
  expect(
    selectedOptionTitle(
      dialog.getByTestId('route-target-preview-1'),
      'Anthropic Messages 归一化目标协议'
    )
  ).toBe('OpenAI Chat');

  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  const row2 = within(dialog.getByTestId('route-target-channel-row-2'));
  expect(row2.getByLabelText('路由优先级 2')).toHaveValue('101');
  expect(row2.getByLabelText('路由权重 2')).toHaveValue('1');
  await chooseOption('路由渠道 2', 'channel-b（b.example.com）');
  await toggleMultiOption('上游协议 2', 'OpenAI Responses');
  await toggleMultiOption('上游协议 2', 'Anthropic Messages');

  const preview2 = within(dialog.getByTestId('route-target-preview-2'));
  expect(preview2.getByLabelText('OpenAI Chat 透传')).toBeInTheDocument();
  expect(preview2.getByLabelText('OpenAI Responses 透传')).toBeInTheDocument();
  expect(preview2.getByLabelText('Anthropic Messages 透传')).toBeInTheDocument();
  expect(
    preview2.queryByRole('combobox', { name: /归一化目标协议/ })
  ).not.toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o',
        priority: 100,
        weight: 1,
        protocols: ['openai_chat', 'openai_responses'],
        normalize_targets: { anthropic_messages: 'openai_chat' }
      },
      {
        channel_id: 'channel-b',
        upstream_model: 'gpt-4o',
        priority: 101,
        weight: 1,
        protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
        normalize_targets: {}
      }
    ]
  });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('模型 entry_protocols 为子集时协议预览仅展示对应对外协议', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const subsetAlias: ModelAliasSummary = {
    ...baseAlias,
    entry_protocols: ['openai_chat', 'anthropic_messages']
  };
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      return undefined;
    }, subsetAlias)
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  const preview = within(dialog.getByTestId('route-target-preview-1'));
  expect(preview.getByLabelText('OpenAI Chat 透传')).toBeInTheDocument();
  expect(preview.getByLabelText('Anthropic Messages 归一化')).toBeInTheDocument();
  expect(
    selectedOptionTitle(
      dialog.getByTestId('route-target-preview-1'),
      'Anthropic Messages 归一化目标协议'
    )
  ).toBe('OpenAI Chat');
  expect(preview.queryByText('OpenAI Responses')).not.toBeInTheDocument();
  expect(preview.queryByLabelText(/OpenAI Responses/)).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('编辑加载该版本全部路由目标并一次性 batch 保存全部目标', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const batchBodies: Array<{
    version_id?: string;
    targets: Array<Record<string, unknown>>;
  }> = [];
  const targetListUrls: string[] = [];
  let targets: RouteTargetListItem[] = [
    makeTarget({
      id: 'target-1',
      channel_id: 'channel-a',
      channel_name: 'channel-a',
      upstream_model: 'gpt-4o-a',
      protocols: ['openai_chat'],
      priority: 10,
      weight: 1
    }),
    makeTarget({
      id: 'target-2',
      channel_id: 'channel-b',
      channel_name: 'channel-b',
      channel_base_url: 'https://b.example.com/v1',
      upstream_model: 'gpt-4o-b',
      protocols: ['openai_chat', 'anthropic_messages'],
      priority: 20,
      weight: 2
    }),
    makeTarget({
      id: 'target-3',
      channel_id: 'channel-a',
      channel_name: 'channel-a',
      upstream_model: 'gpt-4o-d',
      protocols: ['openai_chat'],
      priority: 30,
      weight: 1
    })
  ];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: targets,
          total: targets.length,
          page: 1,
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/models/alias-1/targets?') &&
        method === 'GET'
      ) {
        targetListUrls.push(url);
        const items = targets.map((target) => ({
          ...target,
          provider_code: 'openai',
          channel_status: 'active'
        }));
        return jsonResponse({ items });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as {
          version_id?: string;
          targets: Array<Record<string, unknown>>;
        };
        batchBodies.push(body);
        targets = body.targets.map((item, index) => {
          const existing = item.id
            ? targets.find((target) => target.id === item.id)
            : undefined;
          const base = existing ?? {
            ...targets[2],
            id: `target-new-${index + 1}`
          };
          return {
            ...base,
            version_id: body.version_id ?? base.version_id,
            channel_id: String(item.channel_id),
            channel_name: String(item.channel_id),
            upstream_model: String(item.upstream_model),
            priority: Number(item.priority),
            weight: Number(item.weight),
            protocols: item.protocols as string[]
          } as RouteTargetListItem;
        });
        return jsonResponse({
          items: targets.map((target) => ({
            ...target,
            provider_code: 'openai',
            channel_status: 'active'
          }))
        });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(screen.getAllByText('gpt-4o').length).toBeGreaterThan(0)
  );
  const firstRow = (
    await screen.findAllByText('channel-a')
  )[0].closest('tr');
  if (!firstRow) {
    throw new Error('target row missing');
  }
  fireEvent.click(within(firstRow).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('编辑模型路由')).toBeInTheDocument();
  expect(dialog.getByRole('combobox', { name: '模型别名' })).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toHaveValue('v1');
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-3')).toBeInTheDocument()
  );
  expect(targetListUrls.some((url) => url.includes('version_id=ver-1'))).toBe(
    true
  );
  expect(dialog.getByLabelText('上游模型名')).toHaveValue('gpt-4o-a');
  expect(dialog.getByLabelText('上游模型名 2')).toHaveValue('gpt-4o-b');
  expect(dialog.getByLabelText('上游模型名 3')).toHaveValue('gpt-4o-d');
  expect(dialog.getByLabelText('路由优先级')).toHaveValue('10');
  expect(dialog.getByLabelText('路由优先级 2')).toHaveValue('20');
  expect(dialog.getByLabelText('路由权重 2')).toHaveValue('2');

  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-a-new' }
  });
  await toggleMultiOption('上游协议', 'OpenAI Responses');
  fireEvent.click(dialog.getByRole('button', { name: '删除渠道 2' }));
  await waitFor(() =>
    expect(
      dialog.queryByTestId('route-target-channel-row-3')
    ).not.toBeInTheDocument()
  );
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-3')).toBeInTheDocument()
  );
  expect(dialog.getByLabelText('路由优先级 3')).toHaveValue('31');
  await chooseOption('路由渠道 3', 'channel-b（b.example.com）');
  fireEvent.change(dialog.getByLabelText('上游模型名 3'), {
    target: { value: 'gpt-4o-b' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));

  await waitFor(() => expect(batchBodies).toHaveLength(1));
  expect(batchBodies[0].version_id).toBe('ver-1');
  expect(batchBodies[0].targets).toHaveLength(3);
  expect(batchBodies[0].targets[0]).toEqual({
    id: 'target-1',
    channel_id: 'channel-a',
    upstream_model: 'gpt-4o-a-new',
    priority: 10,
    weight: 1,
    protocols: ['openai_chat', 'openai_responses'],
    normalize_targets: { anthropic_messages: 'openai_chat' }
  });
  expect(batchBodies[0].targets).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        id: 'target-3',
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o-d',
        priority: 30,
        weight: 1
      }),
      expect.objectContaining({
        channel_id: 'channel-b',
        upstream_model: 'gpt-4o-b',
        priority: 31,
        weight: 1,
        protocols: ['openai_chat'],
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      })
    ])
  );
  expect(
    batchBodies[0].targets.filter((target) => target.channel_id === 'channel-b')
  ).toHaveLength(1);
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('抽屉校验至少一行、至少一个上游协议与重复渠道+上游模型', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const postBodies: Record<string, unknown>[] = [];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        postBodies.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
        return jsonResponse({ items: [] });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  expect(dialog.getByRole('button', { name: '删除渠道' })).toBeDisabled();
  await chooseOption('路由渠道', 'channel-a（a.example.com）');

  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  expect(dialog.getByRole('button', { name: '删除渠道' })).not.toBeDisabled();
  await chooseOption('路由渠道 2', 'channel-a（a.example.com）');
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    (
      await dialog.findAllByText(
        '同一版本内不能重复配置相同的渠道与上游模型'
      )
    ).length
  ).toBeGreaterThan(0);
  expect(postBodies).toHaveLength(0);

  await chooseOption('路由渠道 2', 'channel-b（b.example.com）');
  const protocolSelect = dialog
    .getByRole('combobox', { name: '上游协议' })
    .closest('.ant-select') as HTMLElement;
  const clearButton = protocolSelect.querySelector('.ant-select-clear');
  if (!clearButton) {
    throw new Error('protocol clear button missing');
  }
  fireEvent.mouseDown(clearButton);
  const preview1 = within(dialog.getByTestId('route-target-preview-1'));
  expect(preview1.getByText('请选择上游协议')).toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    (await dialog.findAllByText('请至少选择一个上游协议')).length
  ).toBeGreaterThan(0);
  expect(postBodies).toHaveLength(0);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('编辑加载失败时禁用保存与添加，点击重试成功后可保存', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const batchBodies: Array<{
    version_id?: string;
    targets: Array<Record<string, unknown>>;
  }> = [];
  let loadFails = true;
  let getTargetCalls = 0;
  const targets: RouteTargetListItem[] = [
    makeTarget({
      id: 'target-1',
      channel_id: 'channel-a',
      channel_name: 'channel-a',
      upstream_model: 'gpt-4o-a',
      protocols: ['openai_chat'],
      priority: 10,
      weight: 1
    })
  ];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: targets,
          total: targets.length,
          page: 1,
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/models/alias-1/targets?') &&
        method === 'GET'
      ) {
        getTargetCalls += 1;
        if (loadFails) {
          return jsonResponse(
            {
              error: {
                code: 'internal_error',
                message: '服务器内部错误'
              }
            },
            500
          );
        }
        return jsonResponse({
          items: targets.map((target) => ({
            ...target,
            provider_code: 'openai',
            channel_status: 'active'
          }))
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as {
          version_id?: string;
          targets: Array<Record<string, unknown>>;
        };
        batchBodies.push(body);
        return jsonResponse({ items: targets });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  const firstRow = (await screen.findByText('channel-a')).closest('tr');
  if (!firstRow) {
    throw new Error('target row missing');
  }
  fireEvent.click(within(firstRow).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  const retryButton = await dialog.findByRole('button', { name: /^重\s*试$/ });
  expect(dialog.getByText('服务器内部错误')).toBeInTheDocument();
  expect(
    dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ })
  ).toBeDisabled();
  expect(dialog.getByRole('button', { name: '添加渠道' })).toBeDisabled();
  expect(
    dialog.queryByTestId('route-target-channel-row-1')
  ).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  expect(batchBodies).toHaveLength(0);
  expect(getTargetCalls).toBe(1);

  loadFails = false;
  fireEvent.click(retryButton);
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-1')).toBeInTheDocument()
  );
  await waitFor(() => expect(getTargetCalls).toBe(2));
  expect(
    dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ })
  ).not.toBeDisabled();
  expect(dialog.getByRole('button', { name: '添加渠道' })).not.toBeDisabled();
  expect(dialog.getByLabelText('上游模型名')).toHaveValue('gpt-4o-a');
  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-a-retried' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(batchBodies).toHaveLength(1));
  expect(batchBodies[0]).toMatchObject({
    version_id: 'ver-1',
    targets: [
      {
        id: 'target-1',
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o-a-retried',
        priority: 10,
        weight: 1,
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      }
    ]
  });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('编辑加载空路由目标列表后添加首行优先级默认 100', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const targets: RouteTargetListItem[] = [
    makeTarget({
      id: 'target-1',
      channel_id: 'channel-a',
      channel_name: 'channel-a',
      upstream_model: 'gpt-4o-a',
      protocols: ['openai_chat'],
      priority: 10,
      weight: 1
    })
  ];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: targets,
          total: targets.length,
          page: 1,
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/models/alias-1/targets?') &&
        method === 'GET'
      ) {
        return jsonResponse({ items: [] });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  const firstRow = (await screen.findByText('channel-a')).closest('tr');
  if (!firstRow) {
    throw new Error('target row missing');
  }
  fireEvent.click(within(firstRow).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByRole('button', { name: '添加渠道' })).not.toBeDisabled()
  );
  expect(
    dialog.queryByTestId('route-target-channel-row-1')
  ).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-1')).toBeInTheDocument()
  );
  expect(dialog.getByLabelText('路由优先级')).toHaveValue('100');
  expect(dialog.getByRole('button', { name: '删除渠道' })).toBeDisabled();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('归一化目标协议可选：Chat+Responses 渠道 Messages 默认 Chat，改选 Responses 后预览与创建 POST 提交映射', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const postBodies: Record<string, unknown>[] = [];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        const targets = (
          (body.targets ?? []) as Array<Record<string, unknown>>
        ).map((target, index) =>
          makeTarget({
            id: `target-${index + 1}`,
            channel_id: String(target.channel_id),
            upstream_model: String(target.upstream_model),
            protocols: target.protocols as string[],
            normalize_targets: target.normalize_targets as Record<
              string,
              string
            >
          })
        );
        return jsonResponse({ items: targets });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  await chooseOption('路由渠道', 'channel-a（a.example.com）');
  await toggleMultiOption('上游协议', 'OpenAI Responses');

  const preview1 = dialog.getByTestId('route-target-preview-1');
  expect(
    selectedOptionTitle(preview1, 'Anthropic Messages 归一化目标协议')
  ).toBe('OpenAI Chat');

  await chooseOption('Anthropic Messages 归一化目标协议', 'OpenAI Responses');
  expect(
    selectedOptionTitle(preview1, 'Anthropic Messages 归一化目标协议')
  ).toBe('OpenAI Responses');

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o',
        priority: 100,
        weight: 1,
        protocols: ['openai_chat', 'openai_responses'],
        normalize_targets: { anthropic_messages: 'openai_responses' }
      }
    ]
  });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('行上游协议变更时清理失效归一化映射并回退首个协议', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const postBodies: Record<string, unknown>[] = [];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        return jsonResponse({ items: [makeTarget({ id: 'target-created' })] });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  fireEvent.click(await screen.findByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  await chooseOption('路由渠道', 'channel-a（a.example.com）');
  await toggleMultiOption('上游协议', 'OpenAI Responses');
  await chooseOption('Anthropic Messages 归一化目标协议', 'OpenAI Responses');
  const preview1 = dialog.getByTestId('route-target-preview-1');
  expect(
    selectedOptionTitle(preview1, 'Anthropic Messages 归一化目标协议')
  ).toBe('OpenAI Responses');

  await toggleMultiOption('上游协议', 'OpenAI Responses');
  expect(
    selectedOptionTitle(preview1, 'Anthropic Messages 归一化目标协议')
  ).toBe('OpenAI Chat');

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-a',
        upstream_model: 'gpt-4o',
        priority: 100,
        weight: 1,
        protocols: ['openai_chat'],
        normalize_targets: {
          openai_responses: 'openai_chat',
          anthropic_messages: 'openai_chat'
        }
      }
    ]
  });
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('编辑回显 normalize_targets，保存时批量携带各行归一化映射', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const batchBodies: Array<{
    version_id?: string;
    targets: Array<Record<string, unknown>>;
  }> = [];
  const targets: RouteTargetListItem[] = [
    makeTarget({
      id: 'target-1',
      channel_id: 'channel-a',
      channel_name: 'channel-a',
      upstream_model: 'gpt-4o-a',
      protocols: ['openai_chat', 'openai_responses'],
      normalize_targets: { anthropic_messages: 'openai_responses' },
      priority: 10,
      weight: 1
    }),
    makeTarget({
      id: 'target-2',
      channel_id: 'channel-b',
      channel_name: 'channel-b',
      channel_base_url: 'https://b.example.com/v1',
      upstream_model: 'gpt-4o-b',
      protocols: ['openai_chat', 'openai_responses'],
      normalize_targets: { anthropic_messages: 'openai_responses' },
      priority: 20,
      weight: 1
    })
  ];
  vi.stubGlobal(
    'fetch',
    stubBaseFetch((url, method, init) => {
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return jsonResponse({
          items: targets,
          total: targets.length,
          page: 1,
          page_size: 20
        });
      }
      if (
        url.startsWith('/api/admin/v1/models/alias-1/targets?') &&
        method === 'GET'
      ) {
        return jsonResponse({
          items: targets.map((target) => ({
            ...target,
            provider_code: 'openai',
            channel_status: 'active'
          }))
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as {
          version_id?: string;
          targets: Array<Record<string, unknown>>;
        };
        batchBodies.push(body);
        return jsonResponse({ items: targets });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  const firstRow = (await screen.findAllByText('channel-a'))[0].closest('tr');
  if (!firstRow) {
    throw new Error('target row missing');
  }
  fireEvent.click(within(firstRow).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  expect(
    selectedOptionTitle(
      dialog.getByTestId('route-target-preview-1'),
      'Anthropic Messages 归一化目标协议'
    )
  ).toBe('OpenAI Responses');
  expect(
    selectedOptionTitle(
      dialog.getByTestId('route-target-preview-2'),
      'Anthropic Messages 归一化目标协议 2'
    )
  ).toBe('OpenAI Responses');

  await chooseOption('Anthropic Messages 归一化目标协议', 'OpenAI Chat');
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(batchBodies).toHaveLength(1));
  expect(batchBodies[0].targets).toEqual([
    {
      id: 'target-1',
      channel_id: 'channel-a',
      upstream_model: 'gpt-4o-a',
      priority: 10,
      weight: 1,
      protocols: ['openai_chat', 'openai_responses'],
      normalize_targets: { anthropic_messages: 'openai_chat' }
    },
    {
      id: 'target-2',
      channel_id: 'channel-b',
      upstream_model: 'gpt-4o-b',
      priority: 20,
      weight: 1,
      protocols: ['openai_chat', 'openai_responses'],
      normalize_targets: { anthropic_messages: 'openai_responses' }
    }
  ]);
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);
