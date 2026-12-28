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
import type { UsageMappingSummary } from '../api/usageMappings';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-048' }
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

const findModal = async () => {
  await waitFor(() => {
    if (!document.querySelector('.ant-modal-content')) {
      throw new Error('modal missing');
    }
  });
  return within(document.querySelector('.ant-modal-content') as HTMLElement);
};

const superAdmin = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'super_admin' as const,
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const billingItems = [
  {
    id: 'bi-1',
    code: 'text_input',
    name: '文本输入',
    unit: 'token' as const,
    category: 'input' as const,
    description: '',
    status: 'active' as const,
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'bi-2',
    code: 'video_output_tokens',
    name: '视频输出',
    unit: 'token' as const,
    category: 'output' as const,
    description: '多模态视频输出 token',
    status: 'active' as const,
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'bi-3',
    code: 'image_input_count',
    name: '图片输入次数',
    unit: 'image' as const,
    category: 'input' as const,
    description: '',
    status: 'active' as const,
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  },
  {
    id: 'bi-4',
    code: 'custom_billing_item',
    name: '自定义计费项',
    unit: 'custom' as const,
    category: 'fixed' as const,
    description: '自定义计费项',
    status: 'active' as const,
    created_at: '2026-12-25T01:00:00Z',
    updated_at: '2026-12-25T01:00:00Z'
  }
];

const mappings: UsageMappingSummary[] = [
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

const standardProtocols = [
  'openai_chat',
  'openai_responses',
  'anthropic_messages',
  'gemini_generate_content',
  'bedrock_converse',
  'openai_images',
  'openai_audio'
];

const templateLabels: Record<string, string> = {
  openai_chat: 'OpenAI Chat',
  openai_responses: 'OpenAI Responses',
  anthropic_messages: 'Anthropic Messages',
  gemini_generate_content: 'Gemini generateContent',
  bedrock_converse: 'AWS Bedrock Converse',
  openai_images: 'OpenAI Images',
  openai_audio: 'OpenAI Audio',
  deepseek_chat: 'DeepSeek Chat'
};

it('REQ-048 模型管理 Tabs 仅保留模型别名与分组，不再有用量映射入口', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/providers?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  await screen.findByRole('heading', { name: '模型管理' });
  const tabs = await screen.findAllByRole('tab');
  expect(tabs.map((tab) => tab.textContent)).toEqual([
    '模型别名',
    '模型折扣',
    '租户专属折扣',
    '租户分组'
  ]);
  expect(
    screen.queryByRole('tab', { name: '用量映射' })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('tab', { name: '用量字段映射' })
  ).not.toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('REQ-048 计费项列表含视频输出，映射抽屉与表单仅展示 7 个标准协议', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: billingItems,
          total: billingItems.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage-mappings/templates') {
        return jsonResponse({
          protocols: Object.entries(templateLabels).map(
            ([protocolCode, label]) => ({
              protocol_code: protocolCode,
              label,
              items:
                protocolCode === 'deepseek_chat'
                  ? []
                  : [
                      {
                        item_code: 'text_input',
                        config: 'usage.prompt_tokens'
                      },
                      ...(protocolCode === 'gemini_generate_content'
                        ? [
                            {
                              item_code: 'video_output_tokens',
                              config: 'usage.candidatesTokensDetails'
                            }
                          ]
                        : [])
                    ]
            })
          )
        });
      }
      if (url.startsWith('/api/admin/v1/usage-mappings?')) {
        const itemCode = new URL(url, 'http://localhost').searchParams.get(
          'item_code'
        );
        const items = mappings.filter(
          (mapping) => mapping.item_code === itemCode
        );
        return jsonResponse({
          items,
          total: items.length,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/billing-items');
  await screen.findByRole('heading', { name: '计费项' });
  const videoRow = (await screen.findByText('video_output_tokens')).closest(
    'tr'
  );
  if (!videoRow) {
    throw new Error('video_output_tokens row missing');
  }
  expect(within(videoRow).getByText('视频输出')).toBeInTheDocument();
  expect(within(videoRow).getByText('多模态视频输出 token')).toBeInTheDocument();

  const inputRow = (await screen.findByText('text_input')).closest('tr');
  if (!inputRow) {
    throw new Error('text_input row missing');
  }
  fireEvent.click(within(inputRow).getByRole('button', { name: '映射' }));

  const drawerTitle = await screen.findByText('用量映射 · 文本输入(text_input)');
  const drawer = drawerTitle.closest('.ant-drawer') as HTMLElement;
  const drawerView = within(drawer);
  await drawerView.findByText('usage.prompt_tokens');
  const protocolRows = drawer.querySelectorAll(
    '.ant-table-tbody tr.ant-table-row'
  );
  expect(protocolRows.length).toBe(7);
  expect(
    Array.from(protocolRows).map((row) => row.querySelector('span')?.textContent)
  ).toEqual(standardProtocols.map((code) => templateLabels[code]));
  expect(drawerView.getByText('启用')).toBeInTheDocument();
  expect(drawerView.getAllByText('未映射')).toHaveLength(6);
  expect(screen.queryByText('DeepSeek Chat')).not.toBeInTheDocument();

  const chatRow = screen.getByText('OpenAI Chat').closest('tr');
  if (!chatRow) {
    throw new Error('openai chat row missing');
  }
  fireEvent.click(within(chatRow).getByRole('button', { name: '编辑' }));
  let formDialog = await findModal();
  expect(formDialog.getByText('编辑用量映射')).toBeInTheDocument();
  expect(
    formDialog.getByRole('combobox', { name: '映射协议' })
  ).toBeDisabled();
  fireEvent.click(formDialog.getByRole('button', { name: /^取\s*消$/ }));
  await waitFor(() =>
    expect(screen.queryByText('编辑用量映射')).not.toBeInTheDocument()
  );

  const imagesRow = screen.getByText('OpenAI Images').closest('tr');
  if (!imagesRow) {
    throw new Error('openai images row missing');
  }
  fireEvent.click(within(imagesRow).getByRole('button', { name: '新增映射' }));
  formDialog = await findModal();
  expect(formDialog.getByText('新增用量映射')).toBeInTheDocument();
  fireEvent.mouseDown(
    formDialog.getByRole('combobox', { name: '映射协议' })
  );
  await waitFor(() => {
    const optionTexts = Array.from(
      document.querySelectorAll('.ant-select-item-option')
    ).map((element) => element.textContent);
    expect(optionTexts).toEqual([
      'OpenAI Chat（openai_chat）',
      'OpenAI Responses（openai_responses）',
      'Anthropic Messages（anthropic_messages）',
      'Gemini generateContent（gemini_generate_content）',
      'AWS Bedrock Converse（bedrock_converse）',
      'OpenAI Images（openai_images）',
      'OpenAI Audio（openai_audio）'
    ]);
  });
  fireEvent.click(formDialog.getByRole('button', { name: /^取\s*消$/ }));
  await waitFor(() =>
    expect(screen.queryByText('新增用量映射')).not.toBeInTheDocument()
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('REQ-055 映射抽屉按协议模板区分不适用与未映射且保留新增映射', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/billing-items?')) {
        return jsonResponse({
          items: billingItems,
          total: billingItems.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/usage-mappings/templates') {
        return jsonResponse({
          protocols: standardProtocols.map((protocolCode) => ({
            protocol_code: protocolCode,
            label: templateLabels[protocolCode],
            items: [
              { item_code: 'text_input', config: 'usage.prompt_tokens' },
              ...(protocolCode === 'gemini_generate_content'
                ? [
                    {
                      item_code: 'video_output_tokens',
                      config: 'usage.candidatesTokensDetails'
                    }
                  ]
                : [])
            ]
          }))
        });
      }
      if (url.startsWith('/api/admin/v1/usage-mappings?')) {
        return jsonResponse({
          items: [],
          total: 0,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/billing-items');
  await screen.findByRole('heading', { name: '计费项' });
  const videoRow = (await screen.findByText('video_output_tokens')).closest(
    'tr'
  );
  if (!videoRow) {
    throw new Error('video_output_tokens row missing');
  }
  const customRow = (await screen.findByText('custom_billing_item')).closest(
    'tr'
  );
  if (!customRow) {
    throw new Error('custom_billing_item row missing');
  }
  const imageCountRow = (await screen.findByText('image_input_count')).closest(
    'tr'
  );
  if (!imageCountRow) {
    throw new Error('image_input_count row missing');
  }
  fireEvent.click(within(videoRow).getByRole('button', { name: '映射' }));

  const drawerTitle = await screen.findByText(
    '用量映射 · 视频输出(video_output_tokens)'
  );
  const drawer = drawerTitle.closest('.ant-drawer') as HTMLElement;
  const drawerView = within(drawer);
  await waitFor(() => expect(drawerView.getAllByText('不适用')).toHaveLength(6));
  expect(drawerView.getAllByText('未映射')).toHaveLength(1);

  const chatRow = drawerView.getByText('OpenAI Chat').closest('tr');
  if (!chatRow) {
    throw new Error('openai chat row missing');
  }
  expect(within(chatRow).getByText('不适用')).toBeInTheDocument();
  expect(within(chatRow).getByText('—')).toBeInTheDocument();
  expect(
    within(chatRow).getByRole('button', { name: '新增映射' })
  ).toBeInTheDocument();

  const geminiRow = drawerView
    .getByText('Gemini generateContent')
    .closest('tr');
  if (!geminiRow) {
    throw new Error('gemini row missing');
  }
  expect(within(geminiRow).getByText('未映射')).toBeInTheDocument();
  expect(
    within(geminiRow).getByRole('button', { name: '新增映射' })
  ).toBeInTheDocument();

  // 自定义计费项不在预置项集合：7 个协议均显示未映射。
  fireEvent.click(within(customRow).getByRole('button', { name: '映射' }));
  const customTitle = await screen.findByText(
    '用量映射 · 自定义计费项(custom_billing_item)'
  );
  const customDrawer = customTitle.closest('.ant-drawer') as HTMLElement;
  const customView = within(customDrawer);
  await waitFor(() =>
    expect(customView.getAllByText('未映射')).toHaveLength(7)
  );
  expect(customView.queryByText('不适用')).not.toBeInTheDocument();
  expect(
    customView.getAllByRole('button', { name: '新增映射' })
  ).toHaveLength(7);

  // 官方无字段的预置项（如 image_input_count）：7 个协议均显示不适用。
  fireEvent.click(within(imageCountRow).getByRole('button', { name: '映射' }));
  const countTitle = await screen.findByText(
    '用量映射 · 图片输入次数(image_input_count)'
  );
  const countDrawer = countTitle.closest('.ant-drawer') as HTMLElement;
  const countView = within(countDrawer);
  await waitFor(() =>
    expect(countView.getAllByText('不适用')).toHaveLength(7)
  );
  expect(countView.queryByText('未映射')).not.toBeInTheDocument();
  expect(
    countView.getAllByRole('button', { name: '新增映射' })
  ).toHaveLength(7);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
