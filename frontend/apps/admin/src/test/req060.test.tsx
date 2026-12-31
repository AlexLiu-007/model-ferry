/// <reference lib="es2024.promise" />
import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import dayjs from 'dayjs';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { RouteTargetListItem } from '../api/route-targets';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AuthContext } from '../auth/AuthContext';
import { RouteTargetsPage } from '../features/route-targets/RouteTargetsPage';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-060' }
  });

const renderPage = (
  initialEntry = '/route-targets',
  queryClient = createAppQueryClient()
) =>
  render(
    <MemoryRouter
      initialEntries={[initialEntry]}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={queryClient}>
        <AuthContext.Provider
          value={{
            user: {
              id: 'admin-1',
              username: 'admin',
              email: 'admin@example.com',
              display_name: '平台管理员',
              role: 'super_admin',
              status: 'active',
              created_at: '2026-12-25T01:00:00Z'
            },
            initializing: false,
            login: async () => undefined,
            logout: async () => undefined
          }}
        >
          <RouteTargetsPage />
        </AuthContext.Provider>
      </AppProviders>
    </MemoryRouter>
  );

const makeAlias = (
  overrides: Partial<ModelAliasSummary> & Pick<ModelAliasSummary, 'id' | 'name'>
): ModelAliasSummary => ({
  provider_id: null,
  provider_name: '',
  owned_by: '',
  description: '',
  status: 'active',
  target_count: 0,
  is_listed: false,
  active_version_id: null,
  active_version: null,
  version_count: 0,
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
  updated_at: '2026-12-25T01:00:00Z',
  ...overrides
});

const makeVersion = (
  id: string,
  aliasId: string,
  version: string,
  status: 'active' | 'inactive'
) => ({
  id,
  alias_id: aliasId,
  version,
  description: '',
  status,
  activated_at: '2026-12-25T01:00:00Z',
  route_count: 1,
  price_summary: { has_price: false, currency: null, item_count: 0 },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
});

const makeChannel = (
  id: string,
  name: string,
  baseUrl: string
): ChannelSummary => ({
  id,
  name,
  base_url: baseUrl,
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
});

const makeTarget = (
  overrides: Partial<RouteTargetListItem> & Pick<RouteTargetListItem, 'id'>
): RouteTargetListItem => ({
  alias_id: 'alias-1',
  alias_name: 'deepseek-flash',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  channel_id: 'channel-a',
  channel_name: 'anspire-cn',
  channel_base_url: 'https://anspire.example.com/v1',
  upstream_model: 'deepseek-v3',
  protocols: ['openai_chat'],
  normalize_targets: {},
  priority: 50,
  weight: 1,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z',
  ...overrides
});

const aliases = [
  makeAlias({
    id: 'alias-1',
    name: 'deepseek-flash',
    owned_by: 'DeepSeek',
    active_version_id: 'ver-1',
    active_version: 'v1',
    version_count: 2
  }),
  makeAlias({
    id: 'alias-2',
    name: 'qwen-max',
    owned_by: 'Alibaba',
    active_version_id: 'ver-3',
    active_version: 'v3',
    version_count: 2
  })
];

const versions = [
  makeVersion('ver-1', 'alias-1', 'v1', 'active'),
  makeVersion('ver-2', 'alias-1', 'v2', 'inactive'),
  makeVersion('ver-3', 'alias-2', 'v3', 'active'),
  makeVersion('ver-4', 'alias-2', 'v4', 'inactive')
];

const channels = [
  makeChannel('channel-a', 'anspire-cn', 'https://anspire.example.com/v1'),
  makeChannel('channel-b', 'deepseek', 'https://deepseek.example.com/v1')
];

const seedTargets = (): RouteTargetListItem[] => [
  makeTarget({
    id: 'target-1',
    channel_id: 'channel-a',
    channel_name: 'anspire-cn',
    upstream_model: 'deepseek-v3-cn',
    protocols: ['openai_chat', 'anthropic_messages'],
    priority: 50,
    weight: 1,
    updated_at: '2026-12-27T08:00:00Z'
  }),
  makeTarget({
    id: 'target-2',
    channel_id: 'channel-b',
    channel_name: 'deepseek',
    channel_base_url: 'https://deepseek.example.com/v1',
    upstream_model: 'deepseek-v3-global',
    protocols: ['ark_images', 'openai_chat'],
    priority: 51,
    weight: 2,
    updated_at: '2026-12-27T12:30:00Z'
  }),
  makeTarget({
    id: 'target-3',
    alias_id: 'alias-1',
    alias_name: 'deepseek-flash',
    version_id: 'ver-2',
    version: 'v2',
    is_active_version: false,
    channel_id: 'channel-a',
    channel_name: 'anspire-cn',
    upstream_model: 'deepseek-v2',
    protocols: ['openai_chat'],
    priority: 100,
    weight: 1,
    updated_at: '2026-12-26T08:00:00Z'
  }),
  makeTarget({
    id: 'target-4',
    alias_id: 'alias-2',
    alias_name: 'qwen-max',
    version_id: 'ver-3',
    version: 'v3',
    channel_id: 'channel-a',
    channel_name: 'anspire-cn',
    upstream_model: 'qwen-main',
    protocols: ['openai_chat'],
    priority: 90,
    weight: 5,
    updated_at: '2026-12-27T09:00:00Z'
  }),
  makeTarget({
    id: 'target-5',
    alias_id: 'alias-2',
    alias_name: 'qwen-max',
    version_id: 'ver-3',
    version: 'v3',
    channel_id: 'channel-b',
    channel_name: 'deepseek',
    channel_base_url: 'https://deepseek.example.com/v1',
    upstream_model: 'qwen-fallback',
    protocols: ['openai_chat'],
    priority: 90,
    weight: 5,
    updated_at: '2026-12-27T10:00:00Z'
  }),
  makeTarget({
    id: 'target-6',
    alias_id: 'alias-2',
    alias_name: 'qwen-max',
    version_id: 'ver-4',
    version: 'v4',
    is_active_version: false,
    channel_id: 'channel-b',
    channel_name: 'deepseek',
    channel_base_url: 'https://deepseek.example.com/v1',
    upstream_model: 'qwen-old',
    protocols: ['openai_chat'],
    priority: 70,
    weight: 2,
    updated_at: '2026-12-24T08:00:00Z'
  })
];

const installFetchMock = () => {
  const listUrls: string[] = [];
  const editUrls: string[] = [];
  const batchBodies: Array<{
    version_id?: string;
    targets: Array<Record<string, unknown>>;
  }> = [];
  let targets = seedTargets();

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: aliases,
          total: aliases.length,
          page: 1,
          page_size: 100
        });
      }
      const versionMatch = /^\/api\/admin\/v1\/models\/([^/]+)\/versions$/.exec(
        url
      );
      if (versionMatch && method === 'GET') {
        const items = versions.filter(
          (version) => version.alias_id === versionMatch[1]
        );
        return jsonResponse({ items });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: channels,
          total: channels.length,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        listUrls.push(url);
        const parsed = new URL(url, 'http://localhost');
        const aliasId = parsed.searchParams.get('alias_id');
        const versionId = parsed.searchParams.get('version_id');
        const keyword = parsed.searchParams.get('keyword')?.toLowerCase();
        const items = targets.filter((target) => {
          if (aliasId && target.alias_id !== aliasId) {
            return false;
          }
          if (versionId && target.version_id !== versionId) {
            return false;
          }
          if (keyword) {
            return `${target.alias_name} ${target.channel_name} ${target.upstream_model}`
              .toLowerCase()
              .includes(keyword);
          }
          return true;
        });
        return jsonResponse({
          items,
          total: items.length,
          page: 1,
          page_size: 100
        });
      }
      const editMatch =
        /^\/api\/admin\/v1\/models\/([^/]+)\/targets\?/.exec(url);
      if (editMatch && method === 'GET') {
        editUrls.push(url);
        const aliasId = decodeURIComponent(editMatch[1]);
        const versionId = new URL(url, 'http://localhost').searchParams.get(
          'version_id'
        );
        const items = targets
          .filter(
            (target) =>
              target.alias_id === aliasId &&
              (!versionId || target.version_id === versionId)
          )
          .map((target) => ({
            ...target,
            provider_code: 'openai',
            channel_status: 'active'
          }));
        return jsonResponse({ items });
      }
      const batchMatch =
        /^\/api\/admin\/v1\/models\/([^/]+)\/targets\/batch$/.exec(url);
      if (batchMatch && method === 'PUT') {
        const body = JSON.parse(String(init?.body)) as {
          version_id?: string;
          targets: Array<Record<string, unknown>>;
        };
        batchBodies.push(body);
        const aliasId = decodeURIComponent(batchMatch[1]);
        const otherTargets = targets.filter(
          (target) =>
            !(
              target.alias_id === aliasId &&
              target.version_id === body.version_id
            )
        );
        const replacedTargets = body.targets.map((item, index) => ({
          ...targets.find((target) => target.id === item.id),
          id: String(item.id ?? `target-new-${index + 1}`),
          alias_id: aliasId,
          version_id: String(body.version_id ?? ''),
          channel_id: String(item.channel_id),
          channel_name: 'anspire-cn',
          alias_name: 'deepseek-flash',
          version: 'v1',
          is_active_version: true,
          upstream_model: String(item.upstream_model),
          protocols: item.protocols as string[],
          priority: Number(item.priority),
          weight: Number(item.weight),
          created_at: '2026-12-25T01:00:00Z',
          updated_at: '2026-12-25T01:00:00Z'
        })) as typeof targets;
        targets = [...otherTargets, ...replacedTargets];
        return jsonResponse({ items: targets });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  return { listUrls, editUrls, batchBodies };
};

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

const confirmPopover = async (title: string) => {
  const titleElement = await screen.findByText(title);
  const popover = titleElement.closest('.ant-popover');
  if (!popover) {
    throw new Error('popconfirm not found');
  }
  const buttons = within(popover as HTMLElement).getAllByRole('button');
  fireEvent.click(buttons[buttons.length - 1]);
};

const findRowByVersion = async (version: string): Promise<HTMLElement> => {
  const row = (await screen.findByText(version)).closest('tr');
  if (!row) {
    throw new Error(`row for ${version} missing`);
  }
  return row;
};

it('同模型版本多条路由聚合为一行并展示渠道、协议并集、优先级/权重与最新更新时间', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  installFetchMock();

  renderPage();
  const row = await findRowByVersion('v1');
  expect(document.querySelectorAll('.ant-table-tbody tr.ant-table-row')).toHaveLength(
    4
  );

  expect(within(row).getByText('deepseek-flash')).toBeInTheDocument();
  expect(within(row).getByText('生效')).toBeInTheDocument();
  expect(within(row).getByText('anspire-cn')).toBeInTheDocument();
  expect(within(row).getByText('deepseek')).toBeInTheDocument();
  expect(within(row).queryByText('deepseek-v3-cn')).not.toBeInTheDocument();
  expect(
    within(row).queryByText('deepseek-v3-global')
  ).not.toBeInTheDocument();
  expect(
    screen.queryByText(/anspire\.example\.com|deepseek\.example\.com/)
  ).not.toBeInTheDocument();

  const anspireTag = within(row).getByText('anspire-cn');
  expect(anspireTag.getAttribute('title')).toContain('deepseek-v3-cn');
  expect(anspireTag.getAttribute('title')).toContain('优先级 50');
  expect(anspireTag.getAttribute('title')).toContain('权重 1');
  const deepseekTag = within(row).getByText('deepseek');
  expect(deepseekTag.getAttribute('title')).toContain('deepseek-v3-global');
  expect(deepseekTag.getAttribute('title')).toContain('优先级 51');
  expect(deepseekTag.getAttribute('title')).toContain('权重 2');

  const protocolCell = within(row).getAllByRole('cell')[3];
  expect(
    within(protocolCell)
      .getAllByText(/OpenAI Chat|Anthropic Messages|Seedream 图片/)
      .map((element) => element.textContent)
  ).toEqual(['OpenAI Chat', 'Anthropic Messages', 'Seedream 图片']);
  expect(within(protocolCell).getByText('OpenAI Chat')).toHaveAttribute(
    'title',
    'openai_chat · anspire-cn、deepseek'
  );
  expect(within(protocolCell).getByText('Anthropic Messages')).toHaveAttribute(
    'title',
    'anthropic_messages · anspire-cn'
  );

  expect(within(row).getByText('50 / 51')).toBeInTheDocument();
  expect(within(row).getByText('1 / 2')).toBeInTheDocument();
  expect(
    within(row).getByText(
      dayjs('2026-12-27T12:30:00Z').format('YYYY-MM-DD HH:mm:ss')
    )
  ).toBeInTheDocument();

  const v2Row = await findRowByVersion('v2');
  expect(within(v2Row).getByText('deepseek-flash')).toBeInTheDocument();
  expect(within(v2Row).getByText('停用')).toBeInTheDocument();
  expect(within(v2Row).getByText('100')).toBeInTheDocument();
  expect(within(v2Row).getByText('1')).toBeInTheDocument();

  const v3Row = await findRowByVersion('v3');
  expect(within(v3Row).getByText('qwen-max')).toBeInTheDocument();
  expect(within(v3Row).getByText('90')).toBeInTheDocument();
  expect(within(v3Row).queryByText('90 / 90')).not.toBeInTheDocument();
  expect(within(v3Row).getByText('5')).toBeInTheDocument();
  expect(within(v3Row).queryByText('5 / 5')).not.toBeInTheDocument();

  const v4Row = await findRowByVersion('v4');
  expect(within(v4Row).getByText('qwen-max')).toBeInTheDocument();
  expect(within(v4Row).getByText('70')).toBeInTheDocument();
  expect(within(v4Row).getByText('2')).toBeInTheDocument();

  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('模型/版本筛选与关键字搜索、空态正常', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const { listUrls } = installFetchMock();

  renderPage();
  await findRowByVersion('v1');
  expect(await findRowByVersion('v3')).toBeInTheDocument();

  await chooseOption('筛选模型别名', 'deepseek-flash（DeepSeek）');
  await waitFor(() =>
    expect(listUrls.some((url) => url.includes('alias_id=alias-1'))).toBe(true)
  );
  await waitFor(() =>
    expect(screen.queryByText('v3')).not.toBeInTheDocument()
  );
  expect(screen.getByText('v1')).toBeInTheDocument();
  expect(screen.getByText('v2')).toBeInTheDocument();

  await chooseOption('筛选版本', 'v2（停用）');
  await waitFor(() =>
    expect(listUrls.some((url) => url.includes('version_id=ver-2'))).toBe(true)
  );
  await waitFor(() =>
    expect(screen.queryByText('v1')).not.toBeInTheDocument()
  );
  expect(screen.getByText('v2')).toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('搜索模型路由'), {
    target: { value: '不存在的模型' }
  });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(
      listUrls.some(
        (url) =>
          url.includes('keyword=') &&
          url.includes('alias_id=alias-1') &&
          url.includes('version_id=ver-2')
      )
    ).toBe(true)
  );
  expect(await screen.findByText('暂无模型路由')).toBeInTheDocument();

  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('点击编辑打开抽屉并加载该版本全部路由目标', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const { editUrls } = installFetchMock();

  renderPage();
  const row = await findRowByVersion('v1');
  fireEvent.click(within(row).getByRole('button', { name: '编辑' }));

  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('编辑模型路由')).toBeInTheDocument();
  expect(dialog.getByRole('combobox', { name: '模型别名' })).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toBeDisabled();
  expect(dialog.getByLabelText('版本')).toHaveValue('v1');
  await waitFor(() =>
    expect(dialog.getByTestId('route-target-channel-row-2')).toBeInTheDocument()
  );
  expect(
    editUrls.some((url) =>
      url.includes('/api/admin/v1/models/alias-1/targets?version_id=ver-1')
    )
  ).toBe(true);
  expect(dialog.getByLabelText('上游模型名')).toHaveValue('deepseek-v3-cn');
  expect(dialog.getByLabelText('上游模型名 2')).toHaveValue(
    'deepseek-v3-global'
  );
  expect(dialog.getByLabelText('路由优先级')).toHaveValue('50');
  expect(dialog.getByLabelText('路由优先级 2')).toHaveValue('51');
  expect(dialog.getByLabelText('路由权重')).toHaveValue('1');
  expect(dialog.getByLabelText('路由权重 2')).toHaveValue('2');

  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('确认删除逐条删除该组全部路由目标并刷新列表', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const { batchBodies, listUrls } = installFetchMock();

  renderPage();
  const row = await findRowByVersion('v1');
  const listCallsBeforeDelete = listUrls.length;
  fireEvent.click(within(row).getByRole('button', { name: '删除' }));
  await confirmPopover('将删除该模型版本下 2 条模型路由，是否继续？');

  await waitFor(() =>
    expect(batchBodies).toEqual([
      { version_id: 'ver-1', targets: [] }
    ])
  );
  await waitFor(() =>
    expect(listUrls.length).toBeGreaterThan(listCallsBeforeDelete)
  );
  await waitFor(() =>
    expect(screen.queryByText('v1')).not.toBeInTheDocument()
  );
  expect(screen.getByText('v2')).toBeInTheDocument();
  expect(screen.getByText('v3')).toBeInTheDocument();
  expect(screen.getByText('v4')).toBeInTheDocument();
  expect(document.querySelectorAll('.ant-table-tbody tr.ant-table-row')).toHaveLength(
    3
  );

  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('列表加载中显示 loading，加载失败展示错误提示', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const responseGate = Promise.withResolvers<Response>();
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: aliases,
          total: aliases.length,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: channels,
          total: channels.length,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        return responseGate.promise;
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );

  renderPage();
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(document.querySelector('.ant-spin-spinning')).not.toBeNull()
  );

  responseGate.resolve(
    jsonResponse(
      {
        error: {
          code: 'internal_error',
          message: '服务器内部错误'
        }
      },
      500
    )
  );
  expect(await screen.findByText('服务器内部错误')).toBeInTheDocument();
  expect(
    await screen.findByText(/错误码：internal_error/)
  ).toBeInTheDocument();

  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
