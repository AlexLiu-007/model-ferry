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
import type { ModelVersionSummary } from '../api/modelVersions';
import type { ModelPriceSummary } from '../api/prices';
import type { RouteTargetListItem } from '../api/route-targets';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';
import {
  ModelAliasFormModal,
  type ModelAliasFormValues
} from '../features/models/ModelAliasFormModal';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-042' }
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

const toggleOption = async (ariaLabel: string, optionTitle: string) => {
  const combobox = screen.getByRole('combobox', { name: ariaLabel });
  if (combobox.getAttribute('aria-expanded') !== 'true') {
    fireEvent.mouseDown(combobox);
  }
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

const hoverFieldHelp = async (label: string, expected: string | RegExp) => {
  const modal = document.querySelector('.ant-modal-content');
  if (!modal) {
    throw new Error('modal missing');
  }
  const labelElement = within(modal as HTMLElement).getByText(label, {
    selector: 'label'
  });
  const field = labelElement.closest('.ant-form-item');
  const icon = field?.querySelector('.ant-form-item-tooltip');
  if (!icon) {
    throw new Error(`${label} 字段说明图标缺失`);
  }
  fireEvent.mouseEnter(icon);
  expect(await screen.findByText(expected)).toBeInTheDocument();
};

const findModal = async () => {
  await waitFor(() => {
    if (!document.querySelector('.ant-modal-content')) {
      throw new Error('modal missing');
    }
  });
  return within(
    document.querySelector('.ant-modal-content') as HTMLElement
  );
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

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const baseAlias = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '通用模型',
  status: 'active' as const,
  target_count: 1,
  is_listed: true,
  input_modalities: ['text', 'image'] as ('text' | 'image' | 'audio' | 'video')[],
  output_modalities: ['text'] as ('text' | 'image' | 'audio' | 'video')[],
  supports_structured_output: true,
  supports_tools: true,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'max'] as ModelAliasSummary['reasoning_efforts'],
  entry_protocols: ['openai_chat', 'anthropic_messages'] as ModelAliasSummary['entry_protocols'],
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 2,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const versionV1: ModelVersionSummary = {
  id: 'ver-1',
  alias_id: 'alias-1',
  version: 'v1',
  description: '初始版本',
  status: 'active',
  activated_at: '2026-12-25T01:00:00Z',
  route_count: 2,
  price_summary: { has_price: true, currency: 'USD', item_count: 2 },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const versionV2: ModelVersionSummary = {
  id: 'ver-2',
  alias_id: 'alias-1',
  version: 'v2',
  description: '灰度版本',
  status: 'inactive',
  activated_at: null,
  route_count: 0,
  price_summary: { has_price: false, currency: null, item_count: 0 },
  created_at: '2026-12-26T01:00:00Z',
  updated_at: '2026-12-26T01:00:00Z'
};

const priceV1: ModelPriceSummary = {
  id: 'price-v1',
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  currency: 'USD',
  tier_scheme: { levels: [] },
  schedule_id: null,
  schedule_name: null,
  schedule: {},
  items: [
    {
      id: 'item-v1',
      item_code: 'text_input',
      per_units: 1000000,
      prices: { default: 1500000 },
      cost_prices: { default: 0 },
      cost_mode: 'computed',
      cost_mapping: {},
      status: 'active'
    }
  ],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const priceV2: ModelPriceSummary = {
  id: 'price-v2',
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-2',
  version: 'v2',
  is_active_version: false,
  currency: 'CNY',
  tier_scheme: { levels: [] },
  schedule_id: null,
  schedule_name: null,
  schedule: {},
  items: [
    {
      id: 'item-v2',
      item_code: 'text_input',
      per_units: 1000000,
      prices: { default: 800000 },
      cost_prices: { default: 0 },
      cost_mode: 'computed',
      cost_mapping: {},
      status: 'active'
    }
  ],
  created_at: '2026-12-26T01:00:00Z',
  updated_at: '2026-12-26T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-1',
  name: 'openai-main',
  base_url: 'https://api.openai.com',
  protocol_base_urls: {},
  weight: 1,
  status: 'active',
  remark: '',
  key_count: 1,
  auth_config: {
    auth_type: 'none',
    auth_header_name: null,
    auth_value_prefix: null,
    extra_headers: []
  },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

it('模型列表展示当前版本，版本管理抽屉支持列表、新建复制、切换生效与编辑描述', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  let versions: ModelVersionSummary[] = [versionV1, versionV2];
  const createBodies: unknown[] = [];
  const activateUrls: string[] = [];
  const patchBodies: unknown[] = [];
  let nextVersionId = 'ver-3';
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        const active = versions.find((version) => version.status === 'active');
        return jsonResponse({
          items: [
            {
              ...baseAlias,
              active_version_id: active?.id ?? null,
              active_version: active?.version ?? null,
              version_count: versions.length
            }
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: versions });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as {
          version: string;
          description?: string;
          copy_from_version_id?: string | null;
        };
        createBodies.push(body);
        const copied = Boolean(body.copy_from_version_id);
        const created: ModelVersionSummary = {
          id: nextVersionId,
          alias_id: 'alias-1',
          version: body.version,
          description: body.description ?? '',
          status: 'inactive',
          activated_at: null,
          route_count: copied ? 2 : 0,
          price_summary: copied
            ? { has_price: true, currency: 'USD', item_count: 2 }
            : { has_price: false, currency: null, item_count: 0 },
          created_at: '2026-12-26T02:00:00Z',
          updated_at: '2026-12-26T02:00:00Z'
        };
        nextVersionId = nextVersionId === 'ver-3' ? 'ver-4' : 'ver-5';
        versions = [...versions, created];
        return jsonResponse(created, 201);
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions/ver-2/activate' &&
        method === 'POST'
      ) {
        activateUrls.push(url);
        versions = versions.map((version) =>
          version.id === 'ver-2'
            ? {
                ...version,
                status: 'active' as const,
                activated_at: '2026-12-26T03:00:00Z'
              }
            : { ...version, status: 'inactive' as const }
        );
        return jsonResponse(versions.find((version) => version.id === 'ver-2'));
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions/ver-2' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as { description?: string };
        patchBodies.push(body);
        versions = versions.map((version) =>
          version.id === 'ver-2'
            ? { ...version, description: body.description ?? '' }
            : version
        );
        return jsonResponse(versions.find((version) => version.id === 'ver-2'));
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const row = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  expect(within(row).getByText('v1')).toBeInTheDocument();
  expect(within(row).queryByText(/个版本/)).not.toBeInTheDocument();
  fireEvent.click(within(row).getByRole('button', { name: '版本管理' }));
  expect(
    await screen.findByText('版本管理 · gpt-4o')
  ).toBeInTheDocument();
  const drawerTitle = screen.getByText('版本管理 · gpt-4o');
  const drawer = within(
    drawerTitle.closest('.ant-drawer') as HTMLElement
  );
  expect(await drawer.findByText('初始版本')).toBeInTheDocument();
  expect(drawer.getByText('灰度版本')).toBeInTheDocument();
  expect(drawer.getByText('USD · 2 项')).toBeInTheDocument();
  expect(drawer.getByText('无价格')).toBeInTheDocument();
  expect(drawer.getByText('生效')).toBeInTheDocument();
  expect(drawer.getByText('停用')).toBeInTheDocument();
  expect(drawer.getByText('创建时间')).toBeInTheDocument();
  expect(drawer.getByText('激活时间')).toBeInTheDocument();
  const initialV2Row = drawer.getByText('v2').closest('tr');
  if (!initialV2Row) {
    throw new Error('v2 initial row missing');
  }
  expect(
    within(initialV2Row).getByText('2026-12-26 09:00:00')
  ).toBeInTheDocument();

  fireEvent.click(drawer.getByRole('button', { name: '新建版本' }));
  let modal = await findModal();
  expect(
    modal.getByRole('checkbox', { name: '复制当前生效版本路由与价格' })
  ).toBeChecked();
  fireEvent.change(modal.getByLabelText('版本号'), {
    target: { value: 'v3' }
  });
  fireEvent.change(modal.getByLabelText('版本描述'), {
    target: { value: '新版本' }
  });
  fireEvent.click(modal.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    version: 'v3',
    description: '新版本',
    copy_from_version_id: 'ver-1'
  });
  await waitFor(() =>
    expect(document.querySelector('.ant-modal-content')).toBeNull()
  );
  expect(await drawer.findByText('v3')).toBeInTheDocument();

  fireEvent.click(drawer.getByRole('button', { name: '新建版本' }));
  modal = await findModal();
  fireEvent.click(
    modal.getByRole('checkbox', { name: '复制当前生效版本路由与价格' })
  );
  fireEvent.change(modal.getByLabelText('版本号'), {
    target: { value: 'v4' }
  });
  fireEvent.click(modal.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(2));
  expect(createBodies[1]).toEqual({
    version: 'v4',
    description: '',
    copy_from_version_id: null
  });
  await waitFor(() =>
    expect(document.querySelector('.ant-modal-content')).toBeNull()
  );

  const v2Row = (await drawer.findByText('v2')).closest('tr');
  if (!v2Row) {
    throw new Error('v2 row missing');
  }
  fireEvent.click(within(v2Row).getByRole('button', { name: '切换生效' }));
  expect(
    await screen.findByText(
      '切换后新请求将使用该版本路由与价格，历史版本与售价保留'
    )
  ).toBeInTheDocument();
  await confirmPopover('切换后新请求将使用该版本路由与价格，历史版本与售价保留');
  await waitFor(() =>
    expect(activateUrls).toEqual([
      '/api/admin/v1/models/alias-1/versions/ver-2/activate'
    ])
  );
  await waitFor(() => {
    const updatedV2Row = drawer.getByText('v2').closest('tr');
    const updatedV1Row = drawer.getByText('v1').closest('tr');
    expect(within(updatedV2Row as HTMLElement).getByText('生效')).toBeInTheDocument();
    expect(within(updatedV1Row as HTMLElement).getByText('停用')).toBeInTheDocument();
  });

  const updatedV2Row = drawer.getByText('v2').closest('tr');
  if (!updatedV2Row) {
    throw new Error('updated v2 row missing');
  }
  fireEvent.click(
    within(updatedV2Row).getByRole('button', { name: '编辑描述' })
  );
  modal = await findModal();
  expect(
    await modal.findByText('编辑版本描述 · v2')
  ).toBeInTheDocument();
  expect(modal.getByLabelText('版本描述')).toHaveValue('灰度版本');
  fireEvent.change(modal.getByLabelText('版本描述'), {
    target: { value: '更新后的描述' }
  });
  fireEvent.click(modal.getByRole('button', { name: /^保\s*存$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({ description: '更新后的描述' });
  await waitFor(() =>
    expect(document.querySelector('.ant-modal-content')).toBeNull()
  );
  expect(
    await drawer.findByText('更新后的描述')
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 120000);

it('价格配置抽屉支持版本切换、非生效提示、历史版本价格编辑与按版本试算', async () => {
  let pricesByVersion: Record<string, ModelPriceSummary[]> = {
    'ver-1': [priceV1],
    'ver-2': [priceV2]
  };
  const priceUrls: string[] = [];
  const patchBodies: unknown[] = [];
  const previewBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [baseAlias],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: [versionV1, versionV2] });
      }
      if (url.startsWith('/api/admin/v1/models/prices?')) {
        priceUrls.push(url);
        const versionId = new URL(url, 'http://localhost').searchParams.get(
          'version_id'
        );
        const items = versionId ? pricesByVersion[versionId] ?? [] : [];
        return jsonResponse({
          items,
          total: items.length,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models/prices/price-v2' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as {
          items: { prices: Record<string, number> }[];
        };
        patchBodies.push(body);
        const updated: ModelPriceSummary = {
          ...priceV2,
          items: priceV2.items.map((item, index) => ({
            ...item,
            prices: body.items[index]?.prices ?? item.prices
          }))
        };
        pricesByVersion = { ...pricesByVersion, 'ver-2': [updated] };
        return jsonResponse(updated);
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [
            {
              id: 'bi-1',
              code: 'text_input',
              name: '文本输入',
              unit: 'token',
              category: 'input',
              description: '',
              status: 'active',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/admin/v1/billing/preview' && method === 'POST') {
        previewBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse({
          protocol: 'openai_chat',
          version: 'v2',
          version_id: 'ver-2',
          charge: {
            alias_id: 'alias-1',
            pricing_currency: 'CNY',
            total_pricing_micro: 0,
            charge_cny_micro: 0,
            cost_cny_micro: 0,
            margin_cny_micro: 0,
            lines: []
          }
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  const row = (await screen.findByText('gpt-4o')).closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  fireEvent.click(within(row).getByRole('button', { name: '价格配置' }));
  const drawer = within(await screen.findByRole('dialog'));
  expect(await drawer.findByText('价格配置 · gpt-4o')).toBeInTheDocument();
  await waitFor(() =>
    expect(drawer.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  expect(drawer.getByText('售价（default）· 元')).toBeInTheDocument();
  const v1SaleInput = await drawer.findByLabelText('售价 default 1');
  expect(v1SaleInput).toHaveValue('1.5');
  expect(drawer.getByTitle('美元（USD）')).toBeInTheDocument();
  expect(
    drawer.queryByText('非生效版本，不影响线上')
  ).not.toBeInTheDocument();

  await chooseOption('选择版本', 'v2（停用）');
  expect(
    await drawer.findByText('非生效版本，不影响线上')
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(
      priceUrls.some((url) => url.includes('version_id=ver-2'))
    ).toBe(true)
  );
  await waitFor(() =>
    expect(drawer.getByLabelText('售价 default 1')).toHaveValue('0.8')
  );
  expect(drawer.getByTitle('人民币（CNY）')).toBeInTheDocument();

  fireEvent.change(drawer.getByLabelText('售价 default 1'), {
    target: { value: '0.9' }
  });
  fireEvent.click(drawer.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toMatchObject({
    currency: 'CNY',
    items: [
      {
        item_code: 'text_input',
        prices: { default: 900000 }
      }
    ]
  });
  expect(patchBodies[0]).not.toHaveProperty('version_id');

  const previewButton = drawer.getByRole('button', { name: '价格试算' });
  await waitFor(() => expect(previewButton).not.toBeDisabled());
  fireEvent.click(previewButton);
  expect(await screen.findByText('计费试算 · gpt-4o')).toBeInTheDocument();
  const previewDialog = within(
    screen.getByText('计费试算 · gpt-4o').closest('.ant-drawer') as HTMLElement
  );
  expect(previewDialog.getByTitle('v2（停用）')).toBeInTheDocument();
  fireEvent.click(previewDialog.getByRole('button', { name: /^开始试算$/ }));
  await waitFor(() => expect(previewBodies).toHaveLength(1));
  expect(previewBodies[0]).toMatchObject({
    alias_id: 'alias-1',
    version_id: 'ver-2',
    usage: { prompt_tokens: 1000, completion_tokens: 500 }
  });
  const previewBody = previewBodies[0] as { version_id?: string };
  expect(previewBody.version_id).toBe('ver-2');
}, 120000);

it('路由目标列表展示版本列与版本筛选，新建路由目标默认生效版本并可切换版本', async () => {
  const listUrls: string[] = [];
  const postBodies: unknown[] = [];
  const targets: RouteTargetListItem[] = [
    {
      id: 'target-1',
      alias_id: 'alias-1',
      alias_name: 'gpt-4o',
      version_id: 'ver-1',
      version: 'v1',
      is_active_version: true,
      channel_id: 'channel-1',
      channel_name: 'openai-main',
      channel_base_url: 'https://api.openai.com',
      upstream_model: 'gpt-4o-v1',
      protocols: ['openai_chat'],
      normalize_targets: {},
      priority: 100,
      weight: 1,
      created_at: '2026-12-25T01:00:00Z',
      updated_at: '2026-12-25T01:00:00Z'
    },
    {
      id: 'target-2',
      alias_id: 'alias-1',
      alias_name: 'gpt-4o',
      version_id: 'ver-2',
      version: 'v2',
      is_active_version: false,
      channel_id: 'channel-1',
      channel_name: 'openai-main',
      channel_base_url: 'https://api.openai.com',
      upstream_model: 'gpt-4o-v2',
      protocols: ['openai_chat'],
      normalize_targets: {},
      priority: 100,
      weight: 1,
      created_at: '2026-12-26T01:00:00Z',
      updated_at: '2026-12-26T01:00:00Z'
    }
  ];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [baseAlias],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: [versionV1, versionV2] });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: [channel],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        listUrls.push(url);
        const parsed = new URL(url, 'http://localhost');
        const versionId = parsed.searchParams.get('version_id');
        const items = versionId
          ? targets.filter((target) => target.version_id === versionId)
          : targets;
        return jsonResponse({
          items,
          total: items.length,
          page: 1,
          page_size: 20
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/targets/batch' &&
        method === 'PUT'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        const firstTarget = (
          (body.targets ?? []) as Array<Record<string, unknown>>
        )[0] ?? {};
        const created: RouteTargetListItem = {
          ...targets[0],
          id: 'target-3',
          version_id: String(body.version_id),
          version: body.version_id === 'ver-2' ? 'v2' : 'v1',
          is_active_version: body.version_id === 'ver-1',
          upstream_model: String(firstTarget.upstream_model),
          protocols: firstTarget.protocols as string[]
        };
        return jsonResponse({ items: [created] });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(
    await screen.findByText('配置模型在各渠道的上游路由；按优先级升序尝试，失败自动 fallback 到下一路由；同一模型可配置多条路由；生效版本存在模型路由即视为已上架，租户可见')
  ).toBeInTheDocument();
  expect(screen.queryByText('变换方式')).not.toBeInTheDocument();
  await waitFor(() => {
    expect(screen.getAllByText('openai-main')).toHaveLength(2);
  });
  expect(screen.getByText('v1')).toBeInTheDocument();
  expect(screen.getByText('v2')).toBeInTheDocument();
  expect(screen.queryByText('gpt-4o-v1')).not.toBeInTheDocument();
  expect(screen.queryByText('gpt-4o-v2')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: '上游模型' })
  ).not.toBeInTheDocument();
  expect(screen.getAllByText('生效').length).toBeGreaterThanOrEqual(1);
  expect(screen.getAllByText('停用').length).toBeGreaterThanOrEqual(1);

  await chooseOption('筛选版本', 'v2（停用）');
  await waitFor(() =>
    expect(listUrls.some((url) => url.includes('version_id=ver-2'))).toBe(true)
  );
  await waitFor(() =>
    expect(screen.queryByText('v1')).not.toBeInTheDocument()
  );
  expect(screen.getByText('v2')).toBeInTheDocument();
  expect(screen.getAllByText('openai-main')).toHaveLength(1);

  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(await dialog.findByTitle('gpt-4o（OpenAI）')).toBeInTheDocument();
  await waitFor(() =>
    expect(dialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  await chooseOption('版本', 'v2（停用）');
  await chooseOption('路由渠道', 'openai-main（api.openai.com）');
  fireEvent.change(dialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-v2-new' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toMatchObject({
    version_id: 'ver-2',
    targets: [
      {
        channel_id: 'channel-1',
        upstream_model: 'gpt-4o-v2-new',
        protocols: ['openai_chat'],
        normalize_targets: { anthropic_messages: 'openai_chat' }
      }
    ]
  });
  expect(postBodies[0]).not.toHaveProperty('alias_id');
  expect(postBodies[0]).not.toHaveProperty('transform');
  expect(postBodies[0]).not.toHaveProperty('capabilities');
}, 120000);

it('模型别名创建强提示自动转小写，编辑禁用名称且 PATCH 不含 name，布局三行两列描述最后', async () => {
  const createBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  let aliases: ModelAliasSummary[] = [baseAlias];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: aliases,
          total: aliases.length,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [
            {
              id: 'provider-1',
              code: 'openai',
              name: 'OpenAI',
              status: 'active',
              remark: '',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        const created: ModelAliasSummary = {
          ...baseAlias,
          id: 'alias-created',
          name: String(body.name),
          description: String(body.description ?? ''),
          thinking_enabled: body.thinking_enabled !== false,
          reasoning_efforts:
            (body.reasoning_efforts as ModelAliasSummary['reasoning_efforts']) ??
            ['low', 'medium', 'high', 'xhigh', 'max'],
          entry_protocols:
            (body.entry_protocols as ModelAliasSummary['entry_protocols']) ?? [
              'openai_chat',
              'openai_responses',
              'anthropic_messages'
            ],
          active_version_id: 'ver-created-1',
          active_version: 'v1',
          version_count: 1
        };
        aliases = [...aliases, created];
        return jsonResponse(created, 201);
      }
      if (url === '/api/admin/v1/models/alias-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        const updated = { ...baseAlias, ...body } as ModelAliasSummary;
        aliases = aliases.map((alias) =>
          alias.id === 'alias-1' ? updated : alias
        );
        return jsonResponse(updated);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const summaryRow = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!summaryRow) {
    throw new Error('alias summary row missing');
  }
  expect(within(summaryRow).getByText('思考：开')).toBeInTheDocument();
  expect(
    within(summaryRow).getByText('档位：low · max')
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建模型别名' }));
  let dialog = within(await screen.findByRole('dialog'));
  expect(
    dialog.getByText('模型别名创建后不可修改，请仔细填写（自动转为小写）')
  ).toBeInTheDocument();
  expect(
    (document.querySelector('.ant-modal') as HTMLElement).style.width
  ).toBe('760px');
  expect(dialog.getByLabelText('最大上下文 tokens')).toHaveValue('1000000');
  expect(dialog.getByLabelText('最大输出 tokens')).toHaveValue('128000');
  const modalitiesCol = dialog.getByText('输入模态').closest('.ant-col-12');
  expect(modalitiesCol).not.toBeNull();
  expect(
    dialog.getByText('输出模态').closest('.ant-col-12')?.parentElement
  ).toBe(modalitiesCol?.parentElement);
  expect(modalitiesCol?.parentElement).toHaveClass('ant-row');
  const switchesCol = dialog
    .getByText('支持结构化输出')
    .closest('.ant-col-12');
  expect(switchesCol).not.toBeNull();
  expect(
    dialog.getByText('支持工具').closest('.ant-col-12')?.parentElement
  ).toBe(switchesCol?.parentElement);
  const tokensCol = dialog.getByText('最大上下文 tokens').closest('.ant-col-12');
  expect(tokensCol).not.toBeNull();
  expect(
    dialog.getByText('最大输出 tokens').closest('.ant-col-12')?.parentElement
  ).toBe(tokensCol?.parentElement);
  const createDescriptionLabel = dialog.getByText('描述');
  expect(
    dialog
      .getByText('最大输出 tokens')
      .compareDocumentPosition(createDescriptionLabel) &
      Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
  expect(
    createDescriptionLabel.compareDocumentPosition(
      dialog.getByText('能力用于列表摘要与门户模型广场展示。')
    ) & Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
  expect(
    dialog.getByText('思考模式', { selector: 'label' })
  ).toBeInTheDocument();
  const thinkingSwitch = dialog.getByRole('switch', { name: '思考模式' });
  expect(thinkingSwitch).toBeChecked();
  for (const effort of ['low', 'medium', 'high', 'xhigh', 'max']) {
    expect(dialog.getByTitle(effort)).toBeInTheDocument();
  }
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Responses')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  await hoverFieldHelp('推理强度', /minimal→low/);
  expect(
    await screen.findByText(/未传 effort 默认 high（若未支持则取所选最高档）/)
  ).toBeInTheDocument();
  expect(
    await screen.findByText(
      /目标档未选中时取 ≤ 目标档的最高所选档，否则取所选最低档/
    )
  ).toBeInTheDocument();
  fireEvent.click(thinkingSwitch);
  expect(
    dialog.getByRole('combobox', { name: '推理强度' })
  ).toBeDisabled();
  await hoverFieldHelp('思考模式', '关闭后不启用推理');
  fireEvent.click(thinkingSwitch);

  fireEvent.change(dialog.getByLabelText('模型别名'), {
    target: { value: 'DeepSeek-Flash' }
  });
  await chooseOption('归属方', 'OpenAI（openai）');
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toMatchObject({
    name: 'deepseek-flash',
    provider_id: 'provider-1',
    thinking_enabled: true,
    reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
    entry_protocols: [
      'openai_chat',
      'openai_responses',
      'anthropic_messages',
      'gemini_generate_content'
    ]
  });
  expect(createBodies[0]).not.toHaveProperty('reasoning_effort');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const row = (await screen.findByText('gpt-4o')).closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  fireEvent.click(within(row).getByRole('button', { name: '编辑' }));
  dialog = within(await screen.findByRole('dialog'));
  const nameInput = dialog.getByLabelText('模型别名');
  expect(nameInput).toBeDisabled();
  expect(nameInput).toHaveValue('gpt-4o');
  expect(nameInput).toHaveAttribute('title', '创建后不可修改');
  expect(dialog.getByText('创建后不可修改')).toBeInTheDocument();
  expect(dialog.getByLabelText('最大上下文 tokens')).toHaveValue('1000000');
  expect(dialog.getByLabelText('最大输出 tokens')).toHaveValue('128000');
  expect(dialog.getByRole('switch', { name: '思考模式' })).toBeChecked();
  expect(dialog.getByTitle('low')).toBeInTheDocument();
  expect(dialog.getByTitle('max')).toBeInTheDocument();
  expect(dialog.queryByTitle('medium')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('high')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('xhigh')).not.toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(dialog.queryByTitle('OpenAI Responses')).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('switch', { name: '思考模式' }));
  expect(
    dialog.getByRole('combobox', { name: '推理强度' })
  ).toBeDisabled();
  await hoverFieldHelp('思考模式', '关闭后不启用推理');
  fireEvent.change(dialog.getByLabelText('模型描述'), {
    target: { value: '更新描述' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toMatchObject({
    provider_id: 'provider-1',
    description: '更新描述',
    max_context_tokens: 1000000,
    max_output_tokens: 128000,
    thinking_enabled: false,
    reasoning_efforts: ['low', 'max'],
    entry_protocols: ['openai_chat', 'anthropic_messages']
  });
  expect(patchBodies[0]).not.toHaveProperty('reasoning_effort');
  expect(patchBodies[0]).not.toHaveProperty('name');
}, 120000);

it('菜单分组调整为租户与财务与用量计费，计费项独立页可用且系统设置无计费项 Tab', async () => {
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
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const billingView = renderAdmin('/billing-items');
  expect(
    await screen.findByRole('heading', { name: '计费项' })
  ).toBeInTheDocument();
  expect(await screen.findByText('text_input')).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  const financeTitle = within(sidebar)
    .getByText('财务与账单')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  if (financeTitle?.getAttribute('aria-expanded') === 'false') {
    fireEvent.click(financeTitle);
  }
  expect(within(sidebar).getByText('租户')).toBeInTheDocument();
  expect(within(sidebar).queryByText('租户与计费')).not.toBeInTheDocument();
  expect(within(sidebar).getByText('财务与账单')).toBeInTheDocument();
  expect(within(sidebar).getByText('用量计费')).toBeInTheDocument();
  expect(within(sidebar).queryByText('用量分析')).not.toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /充值审核/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /账单报表/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /用量日志/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /计费项/ })
  ).toBeInTheDocument();
  billingView.unmount();

  renderAdmin('/settings');
  expect(
    await screen.findByRole('heading', { name: '系统设置' })
  ).toBeInTheDocument();
  const tabs = await screen.findAllByRole('tab');
  expect(tabs.map((tab) => tab.textContent)).toEqual([
    '基础设置',
    '配置版本'
  ]);
  expect(screen.queryByRole('tab', { name: '计费项' })).not.toBeInTheDocument();
}, 120000);

it('REQ-046 推理强度多选：切换取消、空选阻止提交并规范化回传', async () => {
  const onSubmit = vi.fn(async (_values: ModelAliasFormValues) => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [
            {
              id: 'provider-1',
              code: 'openai',
              name: 'OpenAI',
              status: 'active',
              remark: '',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  render(
    <AppProviders queryClient={createAppQueryClient()}>
      <ModelAliasFormModal
        open
        record={null}
        submitting={false}
        onCancel={() => undefined}
        onSubmit={onSubmit}
      />
    </AppProviders>
  );
  const dialog = within(await screen.findByRole('dialog'));
  for (const effort of ['low', 'medium', 'high', 'xhigh', 'max']) {
    expect(dialog.getByTitle(effort)).toBeInTheDocument();
  }
  fireEvent.change(dialog.getByLabelText('模型别名'), {
    target: { value: 'Effort-Model' }
  });
  await chooseOption('归属方', 'OpenAI（openai）');

  const effortSelect = dialog
    .getByRole('combobox', { name: '推理强度' })
    .closest('.ant-select') as HTMLElement;
  const clearButton = effortSelect.querySelector('.ant-select-clear');
  if (!clearButton) {
    throw new Error('effort clear button missing');
  }
  fireEvent.mouseDown(clearButton);
  for (const effort of ['low', 'medium', 'high', 'xhigh', 'max']) {
    expect(dialog.queryByTitle(effort)).not.toBeInTheDocument();
  }
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await dialog.findByText('请至少选择一种推理强度')
  ).toBeInTheDocument();
  expect(onSubmit).not.toHaveBeenCalled();

  await toggleOption('推理强度', 'high');
  await toggleOption('推理强度', 'low');
  await toggleOption('推理强度', 'max');
  await toggleOption('推理强度', 'medium');
  expect(dialog.getByTitle('medium')).toBeInTheDocument();
  await toggleOption('推理强度', 'medium');
  expect(dialog.queryByTitle('medium')).not.toBeInTheDocument();
  fireEvent.keyDown(dialog.getByRole('combobox', { name: '推理强度' }), {
    key: 'Escape'
  });
  expect(dialog.getByTitle('low')).toBeInTheDocument();
  expect(dialog.getByTitle('high')).toBeInTheDocument();
  expect(dialog.getByTitle('max')).toBeInTheDocument();
  expect(dialog.queryByTitle('xhigh')).not.toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  expect(onSubmit.mock.calls[0][0]).toMatchObject({
    name: 'effort-model',
    provider_id: 'provider-1',
    thinking_enabled: true,
    reasoning_efforts: ['low', 'high', 'max']
  });
}, 120000);

it('REQ-041 对外协议多选：默认全选、清空阻止提交、收窄回传并规范化顺序', async () => {
  const onSubmit = vi.fn(async (_values: ModelAliasFormValues) => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({
          items: [
            {
              id: 'provider-1',
              code: 'openai',
              name: 'OpenAI',
              status: 'active',
              remark: '',
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  render(
    <AppProviders queryClient={createAppQueryClient()}>
      <ModelAliasFormModal
        open
        record={null}
        submitting={false}
        onCancel={() => undefined}
        onSubmit={onSubmit}
      />
    </AppProviders>
  );
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Responses')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(dialog.getByTitle('Gemini generateContent')).toBeInTheDocument();
  fireEvent.change(dialog.getByLabelText('模型别名'), {
    target: { value: 'Protocol-Model' }
  });
  await chooseOption('归属方', 'OpenAI（openai）');

  const protocolSelect = dialog
    .getByRole('combobox', { name: '对外协议' })
    .closest('.ant-select') as HTMLElement;
  const clearButton = protocolSelect.querySelector('.ant-select-clear');
  if (!clearButton) {
    throw new Error('protocol clear button missing');
  }
  fireEvent.mouseDown(clearButton);
  expect(dialog.queryByTitle('OpenAI Chat')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('OpenAI Responses')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('Anthropic Messages')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('Gemini generateContent')).not.toBeInTheDocument();
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await dialog.findByText('请至少选择一种对外协议')
  ).toBeInTheDocument();
  expect(onSubmit).not.toHaveBeenCalled();

  await toggleOption('对外协议', 'Anthropic Messages');
  await toggleOption('对外协议', 'OpenAI Chat');
  await toggleOption('对外协议', 'Gemini generateContent');
  fireEvent.keyDown(dialog.getByRole('combobox', { name: '对外协议' }), {
    key: 'Escape'
  });
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(dialog.getByTitle('Gemini generateContent')).toBeInTheDocument();
  expect(dialog.queryByTitle('OpenAI Responses')).not.toBeInTheDocument();

  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  expect(onSubmit.mock.calls[0][0]).toMatchObject({
    name: 'protocol-model',
    provider_id: 'provider-1',
    entry_protocols: ['openai_chat', 'anthropic_messages', 'gemini_generate_content']
  });
}, 120000);
