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
import type { BillingItemSummary } from '../api/billingItems';
import type { BillingPreviewResponse } from '../api/billing';
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { ModelPriceSummary } from '../api/prices';
import type { RouteTargetListItem } from '../api/route-targets';
import type { UsageMappingSummary } from '../api/usageMappings';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-045' }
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

const superAdmin = { ...adminUser, role: 'super_admin' };

const defaultCapabilities = {
  input_modalities: ['text'] as ModelAliasSummary['input_modalities'],
  output_modalities: ['text'] as ModelAliasSummary['output_modalities'],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: false,
  reasoning_efforts: [
    'low',
    'medium',
    'high',
    'xhigh',
    'max'
  ] as ModelAliasSummary['reasoning_efforts'],
  entry_protocols: [
    'openai_chat',
    'openai_responses',
    'anthropic_messages'
  ] as ModelAliasSummary['entry_protocols']
};

const aliasListed: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '通用模型',
  status: 'active',
  target_count: 1,
  is_listed: true,
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 1,
  input_modalities: ['text', 'image'],
  output_modalities: ['text'],
  supports_structured_output: true,
  supports_tools: true,
  max_context_tokens: 128000,
  max_output_tokens: 8192,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'high', 'max'],
  entry_protocols: ['openai_chat', 'anthropic_messages'],
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const aliasUnlisted: ModelAliasSummary = {
  id: 'alias-2',
  name: 'qwen-max',
  provider_id: null,
  provider_name: '',
  owned_by: 'alibaba',
  description: '',
  status: 'active',
  target_count: 0,
  is_listed: false,
  active_version_id: 'ver-2',
  active_version: 'v1',
  version_count: 1,
  ...defaultCapabilities,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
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

const billingItem: BillingItemSummary = {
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

const baseTarget: RouteTargetListItem = {
  id: 'target-1',
  alias_id: 'alias-1',
  alias_name: 'gpt-4o',
  version_id: 'ver-1',
  version: 'v1',
  is_active_version: true,
  channel_id: 'channel-1',
  channel_name: 'openai-main',
  channel_base_url: 'https://api.openai.com',
  upstream_model: 'gpt-4o-2024-08-06',
  protocols: ['openai_chat'],
  normalize_targets: {},
  priority: 100,
  weight: 1,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const previewResponse: BillingPreviewResponse = {
  protocol: 'openai_chat',
  version: 'v1',
  version_id: 'ver-1',
  charge: {
    alias_id: 'alias-1',
    pricing_currency: 'CNY',
    total_pricing_micro: 1000000,
    charge_cny_micro: 1000000,
    cost_cny_micro: 0,
    margin_cny_micro: 1000000,
    lines: []
  }
};

it('侧边栏新 IA、模型卡片折扣与上架状态/能力摘要', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [aliasListed, aliasUnlisted],
          total: 2,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(
    await screen.findByRole('heading', { name: '模型管理' })
  ).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  for (const title of ['财务与账单', '定价与限流', '用量计费']) {
    const groupTitle = within(sidebar)
      .getByText(title)
      .closest<HTMLElement>('.ant-menu-submenu-title');
    if (groupTitle?.getAttribute('aria-expanded') === 'false') {
      fireEvent.click(groupTitle);
    }
  }
  expect(
    within(sidebar).getByRole('menuitem', { name: '渠道管理' })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: '模型管理' })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: '模型与路由' })
  ).not.toBeInTheDocument();
  expect(
    within(sidebar).getByText('租户')
  ).toBeInTheDocument();
  expect(
    within(sidebar).queryByText('租户与计费')
  ).not.toBeInTheDocument();
  expect(
    within(sidebar).getByText('财务与账单')
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /充值审核/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /账单报表/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByText('用量计费')
  ).toBeInTheDocument();
  expect(
    within(sidebar).queryByText('用量分析')
  ).not.toBeInTheDocument();
  expect(within(sidebar).getByText('定价与限流')).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /租户折扣/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /汇率设置/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /时段规则/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /租户限流/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /计费项/ })
  ).toBeInTheDocument();

  expect(screen.queryAllByRole('tab')).toHaveLength(0);
  expect(
    screen.queryByRole('tab', { name: '模型折扣' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '租户折扣' })
  ).not.toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '模型路由' })).not.toBeInTheDocument();
  expect(screen.queryByRole('tab', { name: '价格' })).not.toBeInTheDocument();

  const listedRow = (await screen.findByText('gpt-4o')).closest('.model-alias-card') as HTMLElement | null;
  const unlistedRow = screen.getByText('qwen-max').closest('.model-alias-card') as HTMLElement | null;
  if (!listedRow || !unlistedRow) {
    throw new Error('alias rows missing');
  }
  expect(within(listedRow).getByText('已上架')).toBeInTheDocument();
  expect(within(unlistedRow).getByText('未上架')).toBeInTheDocument();
  expect(within(listedRow).getByText('无折扣')).toBeInTheDocument();
  expect(within(listedRow).getByRole('button', { name: '设置模型折扣 gpt-4o' })).toBeInTheDocument();
  expect(within(listedRow).getByText('图片')).toBeInTheDocument();
  expect(within(listedRow).getByText('工具')).toBeInTheDocument();
  expect(within(listedRow).getByText('结构化输出')).toBeInTheDocument();
  expect(within(listedRow).getByText('OpenAI Chat')).toBeInTheDocument();
  expect(within(listedRow).getByText('Anthropic Messages')).toBeInTheDocument();
  expect(
    within(listedRow).queryByText('OpenAI Responses')
  ).not.toBeInTheDocument();
  expect(within(unlistedRow).getByText('OpenAI Chat')).toBeInTheDocument();
  expect(within(unlistedRow).getByText('OpenAI Responses')).toBeInTheDocument();
  expect(within(unlistedRow).getByText('Anthropic Messages')).toBeInTheDocument();
  expect(within(listedRow).getByText('思考：开')).toBeInTheDocument();
  expect(
    within(listedRow).getByText('档位：low · high · max')
  ).toBeInTheDocument();
  expect(within(unlistedRow).getByText('思考：关')).toBeInTheDocument();
  expect(
    within(unlistedRow).queryByText(/^档位：/)
  ).not.toBeInTheDocument();
  expect(within(listedRow).queryByText('无扩展能力')).not.toBeInTheDocument();
  expect(
    within(listedRow).queryByRole('button', { name: '模型路由' })
  ).not.toBeInTheDocument();
  expect(within(listedRow).getByRole('button', { name: '版本管理' })).toBeInTheDocument();
  expect(within(listedRow).getByRole('button', { name: '价格配置' })).toBeInTheDocument();
  expect(within(listedRow).getByRole('button', { name: '编辑' })).toBeInTheDocument();
  expect(within(listedRow).getByRole('button', { name: '删除' })).toBeInTheDocument();
  expect(
    within(listedRow).getByText('上下文 128k · 输出 8.2k')
  ).toBeInTheDocument();

  fireEvent.mouseEnter(within(unlistedRow).getByText('未上架'));
  expect(
    await screen.findByText('配置模型路由后自动上架，租户可见')
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('模型能力表单回显、校验并提交默认与完整能力字段', async () => {
  const createBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  let aliases = [aliasListed, aliasUnlisted];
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
      if (url === '/api/admin/v1/models/alias-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        const updated = { ...aliasListed, ...body };
        aliases = aliases.map((alias) =>
          alias.id === 'alias-1' ? (updated as ModelAliasSummary) : alias
        );
        return jsonResponse(updated);
      }
      if (url === '/api/admin/v1/models' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...aliasUnlisted,
            id: 'alias-created',
            name: body.name,
            provider_id: body.provider_id,
            provider_name: 'OpenAI',
            owned_by: 'OpenAI'
          },
          201
        );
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
  fireEvent.click(within(row).getByRole('button', { name: '编辑' }));
  let dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText('模型能力')).toBeInTheDocument();
  expect(dialog.getByText('图片')).toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(dialog.queryByTitle('OpenAI Responses')).not.toBeInTheDocument();
  expect(dialog.getByLabelText('模型别名')).toBeDisabled();
  expect(dialog.getByText('创建后不可修改')).toBeInTheDocument();
  const modalElement = document.querySelector('.ant-modal') as HTMLElement;
  expect(modalElement.style.width).toBe('760px');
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
  const descriptionLabel = dialog.getByText('描述');
  const maxOutputLabel = dialog.getByText('最大输出 tokens');
  expect(
    maxOutputLabel.compareDocumentPosition(descriptionLabel) &
      Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
  expect(
    descriptionLabel.compareDocumentPosition(
      dialog.getByText('能力用于列表摘要与门户模型广场展示。')
    ) & Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
  expect(dialog.getByRole('switch', { name: '支持结构化输出' })).toBeChecked();
  expect(dialog.getByRole('switch', { name: '支持工具' })).toBeChecked();
  expect(dialog.getByRole('switch', { name: '思考模式' })).toBeChecked();
  expect(dialog.getByTitle('low')).toBeInTheDocument();
  expect(dialog.getByTitle('high')).toBeInTheDocument();
  expect(dialog.getByTitle('max')).toBeInTheDocument();
  expect(dialog.queryByTitle('medium')).not.toBeInTheDocument();
  expect(dialog.queryByTitle('xhigh')).not.toBeInTheDocument();
  expect(dialog.getByLabelText('最大上下文 tokens')).toHaveValue('128000');
  expect(dialog.getByLabelText('最大输出 tokens')).toHaveValue('8192');

  fireEvent.change(dialog.getByLabelText('最大输出 tokens'), {
    target: { value: '200000' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  expect(
    await dialog.findByText('最大输出 tokens 不能大于最大上下文 tokens')
  ).toBeInTheDocument();
  expect(patchBodies).toHaveLength(0);

  fireEvent.change(dialog.getByLabelText('最大输出 tokens'), {
    target: { value: '4096' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toMatchObject({
    entry_protocols: ['openai_chat', 'anthropic_messages'],
    input_modalities: ['text', 'image'],
    output_modalities: ['text'],
    supports_structured_output: true,
    supports_tools: true,
    max_context_tokens: 128000,
    max_output_tokens: 4096,
    thinking_enabled: true,
    reasoning_efforts: ['low', 'high', 'max']
  });
  expect(patchBodies[0]).not.toHaveProperty('name');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  fireEvent.click(screen.getByRole('button', { name: '新建模型别名' }));
  dialog = within(await screen.findByRole('dialog'));
  expect(
    dialog.getByText('模型别名创建后不可修改，请仔细填写（自动转为小写）')
  ).toBeInTheDocument();
  expect(dialog.getAllByText('文本').length).toBeGreaterThanOrEqual(2);
  expect(
    dialog.getByRole('switch', { name: '支持结构化输出' })
  ).not.toBeChecked();
  expect(dialog.getByRole('switch', { name: '支持工具' })).not.toBeChecked();
  expect(dialog.getByRole('switch', { name: '思考模式' })).toBeChecked();
  expect(dialog.getByTitle('low')).toBeInTheDocument();
  expect(dialog.getByTitle('medium')).toBeInTheDocument();
  expect(dialog.getByTitle('high')).toBeInTheDocument();
  expect(dialog.getByTitle('xhigh')).toBeInTheDocument();
  expect(dialog.getByTitle('max')).toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Chat')).toBeInTheDocument();
  expect(dialog.getByTitle('OpenAI Responses')).toBeInTheDocument();
  expect(dialog.getByTitle('Anthropic Messages')).toBeInTheDocument();
  expect(dialog.getByLabelText('最大上下文 tokens')).toHaveValue('1000000');
  expect(dialog.getByLabelText('最大输出 tokens')).toHaveValue('128000');
  fireEvent.change(dialog.getByLabelText('模型别名'), {
    target: { value: 'New-Model' }
  });
  await chooseOption('归属方', 'OpenAI（openai）');
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    name: 'new-model',
    provider_id: 'provider-1',
    description: '',
    status: 'active',
    input_modalities: ['text'],
    output_modalities: ['text'],
    supports_structured_output: false,
    supports_tools: false,
    max_context_tokens: 1000000,
    max_output_tokens: 128000,
    thinking_enabled: true,
    reasoning_efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
    entry_protocols: [
      'openai_chat',
      'openai_responses',
      'anthropic_messages',
      'gemini_generate_content'
    ]
  });
}, 60000);

it('价格配置抽屉空态新建、币种仅 CNY/USD、保存并打开试算', async () => {
  const postBodies: unknown[] = [];
  let prices: ModelPriceSummary[] = [];
  const createdPrice: ModelPriceSummary = {
    id: 'price-1',
    alias_id: 'alias-1',
    alias_name: 'gpt-4o',
    version_id: 'ver-1',
    version: 'v1',
    is_active_version: true,
    currency: 'CNY',
    tier_scheme: { levels: [] },
    schedule_id: null,
    schedule_name: null,
    schedule: {},
    items: [
      {
        id: 'item-1',
        item_code: 'text_input',
        per_units: 1000000,
        prices: { default: 3000000 },
        cost_prices: { default: 500000 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ],
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions' &&
        method === 'GET'
      ) {
        return jsonResponse({
          items: [
            {
              id: 'ver-1',
              alias_id: 'alias-1',
              version: 'v1',
              description: '',
              status: 'active',
              activated_at: '2026-12-25T01:00:00Z',
              route_count: 0,
              price_summary: {
                has_price: true,
                currency: 'CNY',
                item_count: 1
              },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/models/prices?')) {
        return jsonResponse({
          items: prices,
          total: prices.length,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/models/prices' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        prices = [createdPrice];
        return jsonResponse(createdPrice, 201);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [aliasListed],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/billing-schedules') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/admin/v1/billing/preview' && method === 'POST') {
        return jsonResponse(previewResponse);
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
  expect(await drawer.findByText('暂无模型价格')).toBeInTheDocument();
  expect(drawer.getByTitle('人民币（CNY）')).toBeInTheDocument();

  fireEvent.mouseDown(drawer.getByRole('combobox', { name: '币种' }));
  expect(await screen.findByTitle('美元（USD）')).toBeInTheDocument();
  expect(screen.queryByTitle('EUR')).not.toBeInTheDocument();
  expect(screen.queryByTitle('JPY')).not.toBeInTheDocument();
  fireEvent.click(screen.getByTitle('美元（USD）'));

  await chooseOption('计量项 1', 'text_input（文本输入）');
  expect(drawer.getByText('售价（default）· 元')).toBeInTheDocument();
  expect(drawer.getByText('成本（default）· 元')).toBeInTheDocument();
  fireEvent.change(drawer.getByLabelText('售价 default 1'), {
    target: { value: '3' }
  });
  fireEvent.change(drawer.getByLabelText('成本 default 1'), {
    target: { value: '0.5' }
  });
  fireEvent.click(drawer.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    alias_id: 'alias-1',
    version_id: 'ver-1',
    currency: 'USD',
    tier_scheme: { levels: [] },
    schedule_id: null,
    items: [
      {
        item_code: 'text_input',
        per_units: 1000000,
        prices: { default: 3000000 },
        cost_prices: { default: 500000 },
        cost_mode: 'computed',
        cost_mapping: {},
        status: 'active'
      }
    ]
  });
  await drawer.findByRole('button', { name: /^保\s*存\s*修\s*改$/ });
  fireEvent.click(drawer.getByRole('button', { name: '价格试算' }));
  expect(await screen.findByText('计费试算 · gpt-4o')).toBeInTheDocument();
}, 60000);

it('路由目标独立页预选、筛选、新建、编辑与删除', async () => {
  const batchBodies: Array<{
    version_id?: string;
    targets: Array<Record<string, unknown>>;
  }> = [];
  const listUrls: string[] = [];
  let targets: RouteTargetListItem[] = [baseTarget];
  let modelsListFetches = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        modelsListFetches += 1;
        return jsonResponse({
          items: [aliasListed, aliasUnlisted],
          total: 2,
          page: 1,
          page_size: 100
        });
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions' &&
        method === 'GET'
      ) {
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
              price_summary: {
                has_price: true,
                currency: 'CNY',
                item_count: 1
              },
              created_at: '2026-12-25T01:00:00Z',
              updated_at: '2026-12-25T01:00:00Z'
            }
          ]
        });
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
        const versionId = new URL(url, 'http://localhost').searchParams.get(
          'version_id'
        );
        const items = targets
          .filter((target) => !versionId || target.version_id === versionId)
          .map((target) => ({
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
            ...baseTarget,
            id: `target-${batchBodies.length + index + 1}`
          };
          return {
            ...base,
            version_id: body.version_id ?? base.version_id,
            channel_id: String(item.channel_id),
            channel_name: 'openai-main',
            upstream_model: String(item.upstream_model),
            protocols: item.protocols as string[],
            priority: Number(item.priority),
            weight: Number(item.weight)
          } as RouteTargetListItem;
        });
        return jsonResponse({ items: targets });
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
  expect(await screen.findByText('openai-main')).toBeInTheDocument();
  expect(
    screen.queryByText('openai-main（api.openai.com）')
  ).not.toBeInTheDocument();
  expect(screen.queryByText('gpt-4o-2024-08-06')).not.toBeInTheDocument();
  expect(
    screen.queryByRole('columnheader', { name: '上游模型' })
  ).not.toBeInTheDocument();
  expect(screen.getByLabelText('搜索模型路由')).toHaveAttribute(
    'placeholder',
    '搜索模型别名/渠道'
  );
  expect(screen.getByText('OpenAI Chat')).toBeInTheDocument();
  expect(screen.queryByText('变换方式')).not.toBeInTheDocument();
  expect(screen.queryByText('passthrough（透传）')).not.toBeInTheDocument();
  expect(screen.getByText('v1')).toBeInTheDocument();
  expect(screen.getByText('生效')).toBeInTheDocument();
  expect(screen.getAllByText('gpt-4o').length).toBeGreaterThanOrEqual(1);
  await waitFor(() =>
    expect(listUrls[listUrls.length - 1]).toContain('alias_id=alias-1')
  );
  expect(screen.getByTitle('gpt-4o（OpenAI）')).toBeInTheDocument();

  fireEvent.change(screen.getByLabelText('搜索模型路由'), {
    target: { value: 'qwen' }
  });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(
      listUrls.some(
        (url) => url.includes('keyword=qwen') && url.includes('alias_id=alias-1')
      )
    ).toBe(true)
  );

  fireEvent.click(screen.getByRole('button', { name: '新建模型路由' }));
  const createDialog = within(await screen.findByRole('dialog'));
  expect(createDialog.getByTitle('gpt-4o（OpenAI）')).toBeInTheDocument();
  expect(createDialog.queryByText('变换方式')).not.toBeInTheDocument();
  expect(createDialog.queryByText('能力覆盖（可选）')).not.toBeInTheDocument();
  await waitFor(() =>
    expect(createDialog.getByTitle('v1（生效）')).toBeInTheDocument()
  );
  await chooseOption('路由渠道', 'openai-main（api.openai.com）');
  fireEvent.change(createDialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-mini' }
  });
  const listCallsBeforeCreate = listUrls.length;
  fireEvent.click(createDialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(batchBodies).toHaveLength(1));
  expect(batchBodies[0]).toMatchObject({
    version_id: 'ver-1',
    targets: [
      {
        channel_id: 'channel-1',
        upstream_model: 'gpt-4o-mini',
        priority: 100,
        weight: 1,
        protocols: ['openai_chat'],
        normalize_targets: { anthropic_messages: 'openai_chat' }
      }
    ]
  });
  expect(batchBodies[0]).not.toHaveProperty('alias_id');
  expect(batchBodies[0]).not.toHaveProperty('transform');
  expect(batchBodies[0]).not.toHaveProperty('capabilities');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  await waitFor(() =>
    expect(listUrls.length).toBeGreaterThan(listCallsBeforeCreate)
  );
  expect(screen.getAllByText('openai-main')).toHaveLength(1);
  const getTargetRows = (): HTMLElement[] =>
    screen.getAllByText('openai-main').map((element) => {
      const row = element.closest('tr');
      if (!row) {
        throw new Error('target row missing');
      }
      return row;
    });
  const rowToEdit = getTargetRows()[0];
  fireEvent.click(within(rowToEdit).getByRole('button', { name: '编辑' }));
  const editDialog = within(await screen.findByRole('dialog'));
  expect(
    editDialog.getByRole('combobox', { name: '模型别名' })
  ).toBeDisabled();
  expect(editDialog.getByLabelText('版本')).toBeDisabled();
  expect(editDialog.getByLabelText('版本')).toHaveValue('v1');
  expect(editDialog.queryByText('渠道（主渠道 + fallback 渠道）')).not.toBeInTheDocument();
  await waitFor(() =>
    expect(
      editDialog.getByTestId('route-target-channel-row-1')
    ).toBeInTheDocument()
  );
  expect(
    editDialog.queryByTestId('route-target-channel-row-2')
  ).not.toBeInTheDocument();
  await waitFor(() =>
    expect(
      editDialog.getAllByTitle('openai-main（api.openai.com）').length
    ).toBeGreaterThanOrEqual(1)
  );
  expect(editDialog.queryByText('变换方式')).not.toBeInTheDocument();
  expect(editDialog.queryByText('能力覆盖（可选）')).not.toBeInTheDocument();
  await waitFor(() =>
    expect(editDialog.getByLabelText('上游模型名')).toHaveValue(
      'gpt-4o-mini'
    )
  );
  fireEvent.change(editDialog.getByLabelText('上游模型名'), {
    target: { value: 'gpt-4o-edited' }
  });
  const listCallsBeforeEditSave = listUrls.length;
  fireEvent.click(editDialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(batchBodies).toHaveLength(2));
  expect(batchBodies[1]).toMatchObject({
    version_id: 'ver-1',
    targets: [
      {
        id: 'target-2',
        channel_id: 'channel-1',
        upstream_model: 'gpt-4o-edited',
        priority: 100,
        weight: 1,
        protocols: ['openai_chat'],
        normalize_targets: { anthropic_messages: 'openai_chat' }
      }
    ]
  });
  expect(batchBodies[1]).not.toHaveProperty('alias_id');
  expect(batchBodies[1]).not.toHaveProperty('transform');
  expect(batchBodies[1]).not.toHaveProperty('capabilities');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );
  await waitFor(() =>
    expect(listUrls.length).toBeGreaterThan(listCallsBeforeEditSave)
  );

  const editedRow = getTargetRows()[0];
  fireEvent.click(within(editedRow).getByRole('button', { name: '删除' }));
  await confirmPopover('将删除该模型版本下 1 条模型路由，是否继续？');
  await waitFor(() => expect(batchBodies).toHaveLength(3));
  expect(batchBodies[2]).toEqual({ version_id: 'ver-1', targets: [] });
  await waitFor(() =>
    expect(screen.getByText('暂无模型路由')).toBeInTheDocument()
  );
  expect(screen.queryByText('openai-main')).not.toBeInTheDocument();
  expect(modelsListFetches).toBeGreaterThan(1);
}, 120000);

it('计费项映射抽屉展示 7 个标准协议并支持新增、校验、编辑、删除', async () => {
  const postBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  const deleteUrls: string[] = [];
  let mappings: UsageMappingSummary[] = [
    {
      id: 'map-1',
      protocol_code: 'openai_chat',
      alias_id: null,
      alias_name: null,
      item_code: 'text_input',
      config: 'usage.prompt_tokens',
      status: 'active',
      updated_at: '2026-12-25T01:00:00Z'
    }
  ];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage-mappings/templates') {
        return jsonResponse({
          protocols: [
            {
              protocol_code: 'openai_chat',
              label: 'OpenAI Chat',
              items: [{ item_code: 'text_input', config: 'usage.prompt_tokens' }]
            },
            ...[
              'openai_responses',
              'anthropic_messages',
              'gemini_generate_content',
              'bedrock_converse',
              'openai_images',
              'openai_audio'
            ].map((protocolCode) => ({
              protocol_code: protocolCode,
              items: [{ item_code: 'text_input', config: 'usage.prompt_tokens' }]
            }))
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/usage-mappings?') && method === 'GET') {
        return jsonResponse({
          items: mappings,
          total: mappings.length,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/usage-mappings' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        postBodies.push(body);
        const created: UsageMappingSummary = {
          id: 'map-2',
          protocol_code: String(body.protocol_code),
          alias_id: null,
          alias_name: null,
          item_code: String(body.item_code),
          config: body.config,
          status: (body.status ?? 'active') as UsageMappingSummary['status'],
          updated_at: '2026-12-25T02:00:00Z'
        };
        mappings = [...mappings, created];
        return jsonResponse(created, 201);
      }
      if (
        url === '/api/admin/v1/usage-mappings/map-1' &&
        method === 'PATCH'
      ) {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        mappings = mappings.map((mapping) =>
          mapping.id === 'map-1'
            ? {
                ...mapping,
                config: body.config,
                status: body.status as UsageMappingSummary['status']
              }
            : mapping
        );
        return jsonResponse(mappings.find((mapping) => mapping.id === 'map-1'));
      }
      if (
        url === '/api/admin/v1/usage-mappings/map-2' &&
        method === 'DELETE'
      ) {
        deleteUrls.push(url);
        mappings = mappings.filter((mapping) => mapping.id !== 'map-2');
        return new Response(null, { status: 204 });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/billing-items');
  expect(
    await screen.findByRole('heading', { name: '计费项' })
  ).toBeInTheDocument();
  const billingRow = (await screen.findByText('text_input')).closest('tr');
  if (!billingRow) {
    throw new Error('billing row missing');
  }
  const actionButtons = within(billingRow).getAllByRole('button');
  expect(actionButtons[0]).toHaveTextContent('映射');
  fireEvent.click(within(billingRow).getByRole('button', { name: '映射' }));

  const drawerTitle = await screen.findByText('用量映射 · 文本输入(text_input)');
  const drawer = drawerTitle.closest('.ant-drawer') as HTMLElement;
  expect(drawer).not.toBeNull();
  const drawerView = within(drawer);
  await drawerView.findByText('usage.prompt_tokens');
  expect(drawerView.getAllByText('未映射').length).toBe(6);
  const protocolRows = drawer.querySelectorAll('.ant-table-tbody tr.ant-table-row');
  expect(protocolRows.length).toBe(7);
  expect(
    Array.from(protocolRows).map((row) => row.querySelector('span')?.textContent)
  ).toEqual([
    'OpenAI Chat',
    'OpenAI Responses',
    'Anthropic Messages',
    'Gemini generateContent',
    'AWS Bedrock Converse',
    'OpenAI Images',
    'OpenAI Audio'
  ]);
  for (const vendorLabel of [
    'DeepSeek Chat',
    'Kimi Chat',
    'Qwen DashScope',
    '火山方舟 Chat',
    '智谱 GLM',
    'MiniMax Chat',
    'OpenRouter',
    'xAI Grok',
    'OpenAI Realtime'
  ]) {
    expect(screen.queryByText(vendorLabel)).not.toBeInTheDocument();
  }

  const responsesRow = screen.getByText('OpenAI Responses').closest('tr');
  if (!responsesRow) {
    throw new Error('protocol row missing');
  }
  expect(within(responsesRow).getByText('未映射')).toBeInTheDocument();
  fireEvent.click(within(responsesRow).getByRole('button', { name: '新增映射' }));
  let formDialog = await findModal();
  expect(formDialog.getByText('新增用量映射')).toBeInTheDocument();
  await chooseOption('映射协议', 'OpenAI Responses（openai_responses）');
  fireEvent.change(formDialog.getByLabelText('映射配置'), {
    target: { value: '{bad' }
  });
  fireEvent.click(formDialog.getByRole('button', { name: /^创\s*建$/ }));
  expect(
    await formDialog.findByText('映射配置 JSON 格式不正确')
  ).toBeInTheDocument();
  expect(postBodies).toHaveLength(0);
  fireEvent.change(formDialog.getByLabelText('映射配置'), {
    target: { value: 'usage.generated_images' }
  });
  fireEvent.click(formDialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    protocol_code: 'openai_responses',
    item_code: 'text_input',
    config: 'usage.generated_images',
    status: 'active'
  });
  await waitFor(() =>
    expect(screen.queryByText('新增用量映射')).not.toBeInTheDocument()
  );
  expect(await drawerView.findByText('usage.generated_images')).toBeInTheDocument();

  const chatRow = screen.getByText('OpenAI Chat').closest('tr');
  if (!chatRow) {
    throw new Error('openai chat row missing');
  }
  fireEvent.click(within(chatRow).getByRole('button', { name: '编辑' }));
  formDialog = await findModal();
  expect(formDialog.getByText('编辑用量映射')).toBeInTheDocument();
  expect(
    formDialog.getByRole('combobox', { name: '映射协议' })
  ).toBeDisabled();
  fireEvent.change(formDialog.getByLabelText('映射配置'), {
    target: { value: '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}' }
  });
  await chooseOption('映射状态', '停用');
  fireEvent.click(formDialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).toEqual({
    config: { sources: [{ paths: ['usage.prompt_tokens'], sign: 1 }] },
    status: 'disabled'
  });
  await waitFor(() =>
    expect(screen.queryByText('编辑用量映射')).not.toBeInTheDocument()
  );

  const responseRowAfterEdit = screen.getByText('OpenAI Responses').closest('tr');
  if (!responseRowAfterEdit) {
    throw new Error('openai responses row missing');
  }
  fireEvent.click(
    within(responseRowAfterEdit).getByRole('button', { name: '删除' })
  );
  await confirmPopover('确认删除协议 OpenAI Responses 的用量映射？');
  await waitFor(() =>
    expect(deleteUrls).toEqual(['/api/admin/v1/usage-mappings/map-2'])
  );
  await waitFor(() =>
    expect(
      within(screen.getByText('OpenAI Responses').closest('tr') as HTMLElement)
        .getByText('未映射')
    ).toBeInTheDocument()
  );
}, 60000);

it('渠道新增/编辑弹窗无认证配置区块，保存不提交 auth_config', async () => {
  const createBodies: unknown[] = [];
  const patchBodies: unknown[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/channels?') && method === 'GET') {
        return jsonResponse({
          items: [channel],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/channels' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        createBodies.push(body);
        return jsonResponse(
          {
            ...channel,
            id: 'channel-created',
            name: body.name,
            base_url: body.base_url
          },
          201
        );
      }
      if (url === '/api/admin/v1/channels/channel-1' && method === 'PATCH') {
        const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
        patchBodies.push(body);
        return jsonResponse({ ...channel, ...body });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/channels');
  expect(
    await screen.findByRole('heading', { name: '渠道管理' })
  ).toBeInTheDocument();
  fireEvent.click(await screen.findByRole('button', { name: '新建渠道' }));
  let dialog = within(await screen.findByRole('dialog'));
  expect(dialog.queryByText('认证配置')).not.toBeInTheDocument();
  expect(dialog.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(dialog.queryByLabelText('认证 Header 名')).not.toBeInTheDocument();
  const createChannelLabels = Array.from(
    document.querySelectorAll('.ant-modal .ant-form-item-label label')
  ).map((element) => element.textContent?.trim());
  expect(createChannelLabels).toEqual([
    '渠道名称',
    'Base URL',
    '各协议 Base URL（可选覆盖）',
    '首个密钥',
    '成本折扣',
    '状态',
    '备注'
  ]);
  expect(dialog.queryByLabelText('渠道权重')).not.toBeInTheDocument();
  fireEvent.change(dialog.getByLabelText('渠道名称'), {
    target: { value: 'new-channel' }
  });
  fireEvent.change(dialog.getByLabelText('Base URL'), {
    target: { value: 'https://new.example.com/v1' }
  });
  fireEvent.click(dialog.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    name: 'new-channel',
    base_url: 'https://new.example.com/v1',
    protocol_base_urls: {},
    cost_discount_bp: 10000,
    status: 'active',
    remark: ''
  });
  expect(createBodies[0]).not.toHaveProperty('auth_config');
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  );

  const channelRow = (await screen.findByText('openai-main')).closest('tr');
  if (!channelRow) {
    throw new Error('channel row missing');
  }
  fireEvent.click(within(channelRow).getByRole('button', { name: '编辑' }));
  dialog = within(await screen.findByRole('dialog'));
  expect(dialog.queryByText('认证配置')).not.toBeInTheDocument();
  expect(dialog.queryByLabelText('认证类型')).not.toBeInTheDocument();
  expect(dialog.queryByLabelText('首个密钥')).not.toBeInTheDocument();
  const editChannelLabels = Array.from(
    document.querySelectorAll('.ant-modal .ant-form-item-label label')
  ).map((element) => element.textContent?.trim());
  expect(editChannelLabels).toEqual([
    '渠道名称',
    'Base URL',
    '各协议 Base URL（可选覆盖）',
    '成本折扣',
    '状态',
    '备注'
  ]);
  fireEvent.click(dialog.getByRole('button', { name: /^保\s*存\s*修\s*改$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0]).not.toHaveProperty('auth_config');
}, 60000);

it('普通管理员打开计费项映射抽屉只读，无新增/编辑/删除按钮', async () => {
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
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: [billingItem],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage-mappings/templates') {
        return jsonResponse({
          protocols: [
            {
              protocol_code: 'openai_chat',
              label: 'OpenAI Chat',
              items: []
            }
          ]
        });
      }
      if (url.startsWith('/api/admin/v1/usage-mappings?')) {
        return jsonResponse({
          items: [
            {
              id: 'map-1',
              protocol_code: 'openai_chat',
              alias_id: null,
              alias_name: null,
              item_code: 'text_input',
              config: 'usage.prompt_tokens',
              status: 'active',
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
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/billing-items');
  expect(
    await screen.findByRole('heading', { name: '计费项' })
  ).toBeInTheDocument();
  const billingRow = (await screen.findByText('text_input')).closest('tr');
  if (!billingRow) {
    throw new Error('billing row missing');
  }
  fireEvent.click(within(billingRow).getByRole('button', { name: '映射' }));
  const drawerTitle = await screen.findByText('用量映射 · 文本输入(text_input)');
  const drawer = drawerTitle.closest('.ant-drawer') as HTMLElement;
  const drawerView = within(drawer);
  expect(
    await drawerView.findByText('当前账号只读：仅超级管理员可维护用量映射')
  ).toBeInTheDocument();
  await drawerView.findByText('usage.prompt_tokens');
  expect(
    drawerView.queryByRole('button', { name: '新增映射' })
  ).not.toBeInTheDocument();
  expect(drawerView.queryByRole('button', { name: '编辑' })).not.toBeInTheDocument();
  expect(drawerView.queryByRole('button', { name: '删除' })).not.toBeInTheDocument();
}, 60000);
