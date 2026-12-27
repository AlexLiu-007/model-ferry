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
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        return jsonResponse(
          makeTarget({
            id: `target-${postBodies.length}`,
            channel_id: String(body.channel_id),
            upstream_model: String(body.upstream_model),
            priority: Number(body.priority),
            weight: Number(body.weight),
            protocols: body.protocols as string[]
          }),
          201
        );
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '路由目标' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无路由目标')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建路由目标' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('新建路由目标')).toBeInTheDocument();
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
  expect(preview2.queryByLabelText(/归一化/)).not.toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(2));
  expect(postBodies[0]).toEqual({
    version_id: 'ver-1',
    channel_id: 'channel-a',
    upstream_model: 'gpt-4o',
    priority: 100,
    weight: 1,
    protocols: ['openai_chat', 'openai_responses']
  });
  expect(postBodies[1]).toEqual({
    version_id: 'ver-1',
    channel_id: 'channel-b',
    upstream_model: 'gpt-4o',
    priority: 101,
    weight: 1,
    protocols: ['openai_chat', 'openai_responses', 'anthropic_messages']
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
    await screen.findByRole('heading', { name: '路由目标' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建路由目标' }));
  const dialog = within(await screen.findByRole('dialog'));
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  const preview = within(dialog.getByTestId('route-target-preview-1'));
  expect(preview.getByLabelText('OpenAI Chat 透传')).toBeInTheDocument();
  expect(preview.getByLabelText('Anthropic Messages 归一化')).toBeInTheDocument();
  expect(preview.queryByText('OpenAI Responses')).not.toBeInTheDocument();
  expect(preview.queryByLabelText(/OpenAI Responses/)).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('编辑加载该版本全部路由目标并按差异提交 PATCH/POST/DELETE', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const patchBodies: Record<string, unknown>[] = [];
  const postBodies: Record<string, unknown>[] = [];
  const deleteUrls: string[] = [];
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
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        const created = makeTarget({
          id: `target-new-${postBodies.length}`,
          version_id: String(body.version_id),
          channel_id: String(body.channel_id),
          channel_name: String(body.channel_id),
          upstream_model: String(body.upstream_model),
          priority: Number(body.priority),
          weight: Number(body.weight),
          protocols: body.protocols as string[]
        });
        targets = [...targets, created];
        return jsonResponse(created, 201);
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/target-1' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        targets = targets.map((target) =>
          target.id === 'target-1'
            ? {
                ...target,
                channel_id: String(body.channel_id ?? target.channel_id),
                upstream_model: String(body.upstream_model),
                priority: Number(body.priority),
                weight: Number(body.weight),
                protocols: body.protocols as string[]
              }
            : target
        );
        return jsonResponse(targets.find((target) => target.id === 'target-1'));
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/target-2' &&
        method === 'DELETE'
      ) {
        deleteUrls.push(url);
        targets = targets.filter((target) => target.id !== 'target-2');
        return new Response(null, { status: 204 });
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '路由目标' })
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(screen.getAllByText('gpt-4o').length).toBeGreaterThan(0)
  );
  const firstRow = (await screen.findByText('channel-a')).closest('tr');
  if (!firstRow) {
    throw new Error('target row missing');
  }
  fireEvent.click(within(firstRow).getByRole('button', { name: '编辑' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('编辑路由目标')).toBeInTheDocument();
  expect(dialog.getByRole('combobox', { name: '模型别名' })).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toHaveValue('v1');
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  expect(targetListUrls.some((url) => url.includes('version_id=ver-1'))).toBe(
    true
  );
  expect(dialog.getByLabelText('上游模型名')).toHaveValue('gpt-4o-a');
  expect(dialog.getByLabelText('上游模型名 2')).toHaveValue('gpt-4o-b');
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
      dialog.queryByTestId('route-target-channel-row-2')
    ).not.toBeInTheDocument()
  );
  fireEvent.click(dialog.getByRole('button', { name: '添加渠道' }));
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  expect(dialog.getByLabelText('路由优先级 2')).toHaveValue('11');
  await chooseOption('路由渠道 2', 'channel-b（b.example.com）');
  fireEvent.change(dialog.getByLabelText('上游模型名 2'), {
    target: { value: 'gpt-4o-c' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));

  await waitFor(() => expect(patchBodies).toHaveLength(1));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  await waitFor(() => expect(deleteUrls).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    channel_id: 'channel-a',
    upstream_model: 'gpt-4o-a-new',
    priority: 10,
    weight: 1,
    protocols: ['openai_chat', 'openai_responses']
  });
  expect(postBodies[0]).toEqual({
    version_id: 'ver-1',
    channel_id: 'channel-b',
    upstream_model: 'gpt-4o-c',
    priority: 11,
    weight: 1,
    protocols: ['openai_chat']
  });
  expect(deleteUrls).toEqual(['/api/admin/v1/models/alias-1/targets/target-2']);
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
      if (url === '/api/admin/v1/models/alias-1/targets' && method === 'POST') {
        postBodies.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
        return jsonResponse(makeTarget({ id: 'target-created' }), 201);
      }
      return undefined;
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '路由目标' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '新建路由目标' }));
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
