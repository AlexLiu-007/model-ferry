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
import type { KeySummary } from '../api/keys';
import type { PortalModel } from '../api/models';
import type { UsageRequestDetail, UsageRequestItem } from '../api/usage';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (
  body: unknown,
  status = 200,
  headers: Record<string, string> = {}
): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json',
      'x-request-id': 'req-hardening',
      ...headers
    }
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

const owner = {
  id: 'u-owner',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  tenant_id: 'tenant-1'
};

const meResponse = (user: typeof member | typeof owner): Response =>
  jsonResponse({
    user,
    tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
  });

const walletResponse = (): Response =>
  jsonResponse({
    balance: 0,
    currency: 'CNY',
    updated_at: '2026-12-25T06:00:00Z'
  });

const publicConfig = {
  platform_name: 'Model Ferry',
  registration_enabled: true,
  invite_enabled: true,
  recharge_account_name: 'Acme 科技有限公司',
  recharge_bank_name: '招商银行上海分行',
  recharge_account_number: '6222000012345678',
  recharge_instructions: '请在备注中填写租户名称'
};

const makeKey = (overrides: Partial<KeySummary> = {}): KeySummary => ({
  id: 'key-1',
  name: '生产 Key',
  key_prefix: 'sk-mf-abc',
  status: 'active',
  approval_status: 'approved',
  reviewed_by: null,
  reviewed_at: null,
  created_by: 'u-member',
  created_by_name: 'Member',
  created_by_role: 'member',
  assigned_user_id: null,
  assigned_user_name: null,
  allowed_models: [],
  rpm_limit: null,
  tpm_limit: null,
  last_used_at: null,
  secret_available: true,
  created_at: '2026-12-26T00:00:00Z',
  updated_at: '2026-12-26T00:00:00Z',
  ...overrides
});

const selectOption = async (label: string, text: string) => {
  fireEvent.mouseDown(screen.getByRole('combobox', { name: label }));
  const matches = await screen.findAllByText(text);
  const option = matches.find((element) =>
    element.closest('.ant-select-item-option')
  );
  expect(option).toBeTruthy();
  fireEvent.click(option as HTMLElement);
};

const modelCardNames = (): string[] =>
  Array.from(document.querySelectorAll('.model-plaza-card__title')).map(
    (element) => element.textContent ?? ''
  );

const stubClipboard = (writeText: (text: string) => Promise<void>) => {
  const original = navigator.clipboard;
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText }
  });
  return () => {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: original
    });
  };
};

it('仪表盘失败态展示 — 与错误 Alert，仅在总览成功且无 Key 时展示引导并按租户用户记忆关闭', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  let failAll = true;
  const keysRequests: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url.startsWith('/api/portal/v1/usage/overview')) {
        if (failAll) {
          return jsonResponse(
            {
              error: {
                code: 'internal_error',
                message: '总览服务异常',
                request_id: 'req-ov-err'
              }
            },
            500
          );
        }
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
          cache_hit_rate: 0,
          total_tokens: 0,
          cost_micro: 0,
          avg_ttft_ms: 0,
          avg_duration_ms: 0,
          days: []
        });
      }
      if (url.startsWith('/api/portal/v1/usage/report?')) {
        const group = new URL(url, 'http://portal.test').searchParams.get(
          'group_by'
        );
        if (failAll) {
          return jsonResponse(
            {
              error: {
                code: 'internal_error',
                message: group === 'model' ? '模型排行服务异常' : 'Key 排行服务异常',
                request_id: 'req-report-err'
              }
            },
            500
          );
        }
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 5 });
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        keysRequests.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  try {
    const view = renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    expect(await screen.findByText('总览服务异常')).toBeInTheDocument();
    expect(await screen.findByText('模型排行服务异常')).toBeInTheDocument();
    expect(await screen.findByText('Key 排行服务异常')).toBeInTheDocument();

    const board = document.querySelector<HTMLElement>(
      '.dashboard-stat-board'
    ) as HTMLElement;
    expect(within(board).getAllByText('—').length).toBeGreaterThanOrEqual(7);
    expect(within(board).queryByText('¥0.00')).not.toBeInTheDocument();
    expect(
      screen.getAllByText('加载失败，请稍后重试').length
    ).toBeGreaterThanOrEqual(3);
    expect(keysRequests).toHaveLength(0);
    expect(screen.queryByText('快速开始')).not.toBeInTheDocument();

    failAll = false;
    for (const button of screen.getAllByRole('button', { name: /重\s*试/ })) {
      fireEvent.click(button);
    }
    expect(await screen.findByText('快速开始')).toBeInTheDocument();
    expect(keysRequests.length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('当前周期暂无调用')).toBeInTheDocument();
    expect(screen.getByText('暂无可展示的调用趋势')).toBeInTheDocument();
    expect(screen.getByText('暂无可展示的资源消耗')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: '不再提示' }));
    expect(
      window.localStorage.getItem('mf_portal_onboarding_dismissed:tenant-1:u-member')
    ).toBe('1');
    expect(screen.queryByText('快速开始')).not.toBeInTheDocument();

    view.unmount();
    renderPortal('/usage');
    expect(
      await screen.findByRole('heading', { name: '仪表盘' })
    ).toBeInTheDocument();
    expect(await screen.findByText('当前周期暂无调用')).toBeInTheDocument();
    expect(screen.queryByText('快速开始')).not.toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    errorSpy.mockRestore();
  }
}, 120000);

it('模型广场支持协议/能力筛选与排序、键盘打开详情、Gemini 示例、审批 Key 过滤与复制失败提示', async () => {
  vi.stubEnv('VITE_GATEWAY_PUBLIC_BASE_URL', '');
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const model = (overrides: Partial<PortalModel>): PortalModel => ({
    id: 'm',
    name: 'model',
    owned_by: 'Acme',
    provider_id: 'prov-acme',
    provider_name: 'Acme',
    protocols: ['openai_chat'],
    description: '',
    input_modalities: ['text'],
    output_modalities: ['text'],
    supports_structured_output: false,
    supports_tools: false,
    max_context_tokens: 128000,
    max_output_tokens: 8192,
    thinking_enabled: false,
    reasoning_efforts: [],
    pricing: null,
    ...overrides
  });
  const models: PortalModel[] = [
    model({
      id: 'm-a',
      name: 'alpha-gpt',
      supports_tools: true,
      max_context_tokens: 128000,
      pricing: {
        currency: 'CNY',
        default_level: 'default',
        input_per_million_micro: 3_000_000,
        output_per_million_micro: 5_000_000,
        levels: [{ key: 'default', when: {} }],
        items: []
      }
    }),
    model({
      id: 'm-b',
      name: 'beta-gemini',
      protocols: ['gemini_generate_content'],
      supports_structured_output: true,
      thinking_enabled: true,
      max_context_tokens: 1000000,
      pricing: {
        currency: 'CNY',
        default_level: 'default',
        input_per_million_micro: 1_000_000,
        output_per_million_micro: 2_000_000,
        levels: [{ key: 'default', when: {} }],
        items: []
      }
    }),
    model({
      id: 'm-c',
      name: 'gamma-claude',
      protocols: ['anthropic_messages'],
      supports_tools: true,
      supports_structured_output: true,
      thinking_enabled: true,
      max_context_tokens: 200000,
      pricing: {
        currency: 'USD',
        default_level: 'default',
        input_per_million_micro: 2_000_000,
        output_per_million_micro: 10_000_000,
        levels: [{ key: 'default', when: {} }],
        items: []
      }
    }),
    model({
      id: 'm-d',
      name: 'delta-unknown',
      protocols: ['ark_chat'],
      max_context_tokens: null
    })
  ];
  const keyRequests: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: models });
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        keyRequests.push(url);
        const page = new URL(url, 'http://portal.test').searchParams.get('page');
        if (page === '1') {
          return jsonResponse({
            items: [
              makeKey(),
              makeKey({
                id: 'key-pending',
                name: '待审批 Key',
                key_prefix: 'sk-mf-pend',
                approval_status: 'pending'
              })
            ],
            total: 3,
            page: 1,
            page_size: 100
          });
        }
        return jsonResponse({
          items: [
            makeKey({
              id: 'key-old',
              name: '待重建 Key',
              key_prefix: 'sk-mf-old',
              secret_available: false
            })
          ],
          total: 3,
          page: 2,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockResolvedValue();
  const restoreClipboard = stubClipboard(writeText);

  try {
    renderPortal('/models');
    expect(await screen.findByText('alpha-gpt')).toBeInTheDocument();
    expect(modelCardNames()).toEqual([
      'alpha-gpt',
      'beta-gemini',
      'gamma-claude',
      'delta-unknown'
    ]);

    const protocolGroup = screen.getByRole('group', { name: '协议' });
    fireEvent.click(
      within(protocolGroup).getByRole('button', {
        name: 'Gemini generateContent'
      })
    );
    expect(screen.getByText('beta-gemini')).toBeInTheDocument();
    expect(screen.queryByText('alpha-gpt')).not.toBeInTheDocument();
    expect(
      screen.getByText('协议：Gemini generateContent')
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '清除筛选' }));

    const capabilityGroup = screen.getByRole('group', { name: '能力' });
    fireEvent.click(
      within(capabilityGroup).getByRole('button', { name: '支持工具' })
    );
    expect(screen.getByText('alpha-gpt')).toBeInTheDocument();
    expect(screen.getByText('gamma-claude')).toBeInTheDocument();
    expect(screen.queryByText('beta-gemini')).not.toBeInTheDocument();
    fireEvent.click(
      within(capabilityGroup).getByRole('button', { name: '支持结构化输出' })
    );
    expect(screen.getByText('gamma-claude')).toBeInTheDocument();
    expect(screen.queryByText('alpha-gpt')).not.toBeInTheDocument();
    expect(screen.getByText('能力：支持工具')).toBeInTheDocument();
    expect(screen.getByText('能力：支持结构化输出')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '清除筛选' }));

    await selectOption('排序', '上下文从大到小');
    await waitFor(() =>
      expect(modelCardNames()).toEqual([
        'beta-gemini',
        'gamma-claude',
        'alpha-gpt',
        'delta-unknown'
      ])
    );
    expect(screen.getByText('排序：上下文从大到小')).toBeInTheDocument();

    await selectOption('排序', '输入价格从低到高（原币）');
    await waitFor(() =>
      expect(modelCardNames()).toEqual([
        'beta-gemini',
        'gamma-claude',
        'alpha-gpt',
        'delta-unknown'
      ])
    );
    await selectOption('排序', '输出价格从低到高（原币）');
    await waitFor(() =>
      expect(modelCardNames()).toEqual([
        'beta-gemini',
        'alpha-gpt',
        'gamma-claude',
        'delta-unknown'
      ])
    );
    expect(screen.getByText('排序：输出价格从低到高（原币）')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '清除筛选' }));
    await waitFor(() =>
      expect(modelCardNames()).toEqual([
        'alpha-gpt',
        'beta-gemini',
        'gamma-claude',
        'delta-unknown'
      ])
    );

    const betaCard = screen.getByRole('button', {
      name: '查看模型详情 beta-gemini'
    });
    fireEvent.keyDown(betaCard, { key: 'Enter' });
    const dialog = await screen.findByRole('dialog');
    const curlText = dialog.querySelector('.model-plaza-curl code')?.textContent ?? '';
    expect(curlText).toContain(
      'curl -X POST https://api.example.com/v1beta/models/beta-gemini:generateContent'
    );
    expect(curlText).toContain('-H "x-goog-api-key: $API_KEY"');
    expect(curlText).toContain('{"contents":[{"parts":[{"text":"Hello"}]}]}');
    fireEvent.click(dialog.querySelector('.ant-drawer-close') as HTMLElement);
    await waitFor(() =>
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    );

    fireEvent.keyDown(
      screen.getByRole('button', { name: '查看模型详情 alpha-gpt' }),
      { key: ' ' }
    );
    const spaceDialog = await screen.findByRole('dialog');
    expect(spaceDialog).toBeInTheDocument();
    fireEvent.click(
      spaceDialog.querySelector('.ant-drawer-close') as HTMLElement
    );
    await waitFor(() =>
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    );

    fireEvent.click(
      screen.getByRole('button', { name: '查看模型详情 alpha-gpt' })
    );
    const keyDialog = await screen.findByRole('dialog');
    fireEvent.mouseDown(
      within(keyDialog).getByRole('combobox', { name: 'API Key' })
    );
    await waitFor(() => expect(keyRequests).toHaveLength(2));
    expect(keyRequests.map((url) => new URL(url, 'http://x').searchParams.get('page'))).toEqual([
      '1',
      '2'
    ]);
    expect(
      keyRequests.every((url) => {
        const parsed = new URL(url, 'http://x');
        return (
          parsed.searchParams.get('status') === 'active' &&
          parsed.searchParams.get('page_size') === '100'
        );
      })
    ).toBe(true);
    expect(
      await screen.findByText('生产 Key · sk-mf-abc…')
    ).toBeInTheDocument();
    expect(screen.queryByText(/待审批 Key/)).not.toBeInTheDocument();
    const oldOption = await screen.findByText('待重建 Key · sk-mf-old…（需重建）');
    expect(oldOption.closest('.ant-select-item-option')).toHaveClass(
      'ant-select-item-option-disabled'
    );
    fireEvent.click(
      keyDialog.querySelector('.ant-drawer-close') as HTMLElement
    );
    await waitFor(() =>
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    );

    writeText.mockRejectedValueOnce(new Error('权限被拒绝'));
    fireEvent.click(
      screen.getByRole('button', { name: '复制模型名称 alpha-gpt' })
    );
    expect(
      await screen.findByText('复制失败，请手动复制模型名称')
    ).toBeInTheDocument();
    expect(
      await screen.findByText(/请手动选中模型名称后复制/)
    ).toBeInTheDocument();
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    restoreClipboard();
    errorSpy.mockRestore();
  }
}, 120000);

it('API Key 列表按需复制完整 Key、禁用不可复制 Key 并分页加载全部成员', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const keys = [
    makeKey({ id: 'key-ok', name: '可复制 Key', key_prefix: 'sk-mf-ok' }),
    makeKey({
      id: 'key-old',
      name: '旧 Key',
      key_prefix: 'sk-mf-old',
      secret_available: false
    }),
    makeKey({
      id: 'key-forbidden',
      name: '无权限 Key',
      key_prefix: 'sk-mf-forbid'
    })
  ];
  const secretRequests: string[] = [];
  const memberRequests: string[] = [];
  const SECRET = 'sk-mf-full-secret-123456789';
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(owner);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({
          items: [
            {
              id: 'm-gpt',
              name: 'gpt-4o',
              owned_by: 'openai',
              provider_id: 'provider-openai',
              provider_name: 'OpenAI',
              protocols: ['openai_chat'],
              description: '',
              thinking_enabled: false,
              reasoning_efforts: []
            }
          ]
        });
      }
      if (url.startsWith('/api/portal/v1/keys?') && !url.includes('/secret')) {
        return jsonResponse({
          items: keys,
          total: keys.length,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/portal/v1/keys/key-ok/secret') {
        secretRequests.push(url);
        return jsonResponse({ id: 'key-ok', key: SECRET });
      }
      if (url === '/api/portal/v1/keys/key-forbidden/secret') {
        secretRequests.push(url);
        return jsonResponse(
          {
            error: {
              code: 'forbidden',
              message: '无权复制该 Key 的完整值',
              request_id: 'req-forbidden'
            }
          },
          403
        );
      }
      if (url.startsWith('/api/portal/v1/tenant/members?')) {
        memberRequests.push(url);
        const page = new URL(url, 'http://portal.test').searchParams.get('page');
        if (page === '1') {
          return jsonResponse({
            items: [
              {
                id: 'u-1',
                email: 'first@acme.test',
                display_name: 'First',
                role: 'member',
                status: 'active',
                disabled_reason: null,
                registered_at: '2026-12-24T01:00:00Z',
                last_login_at: null
              }
            ],
            total: 2,
            page: 1,
            page_size: 100
          });
        }
        return jsonResponse({
          items: [
            {
              id: 'u-2',
              email: 'second@acme.test',
              display_name: 'Second',
              role: 'member',
              status: 'active',
              disabled_reason: null,
              registered_at: '2026-12-24T01:00:00Z',
              last_login_at: null
            }
          ],
          total: 2,
          page: 2,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockResolvedValue();
  const restoreClipboard = stubClipboard(writeText);

  try {
    renderPortal('/keys');
    expect(
      await screen.findByRole('heading', { name: 'API Key' })
    ).toBeInTheDocument();
    expect(
      screen.getByText('密钥可在列表按需复制，请妥善保管并在泄露后立即删除重建')
    ).toBeInTheDocument();

    const okRow = (await screen.findByText('可复制 Key')).closest('tr') as HTMLElement;
    fireEvent.click(within(okRow).getByRole('button', { name: '复制' }));
    await waitFor(() => expect(secretRequests).toContain('/api/portal/v1/keys/key-ok/secret'));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(SECRET));
    expect(await screen.findByText('完整 Key 已复制')).toBeInTheDocument();

    const oldRow = screen.getByText('旧 Key').closest('tr') as HTMLElement;
    const oldButton = within(oldRow).getByRole('button', { name: /复制/ });
    expect(oldButton).toBeDisabled();
    fireEvent.mouseEnter(oldButton.parentElement as HTMLElement);
    expect(
      await screen.findByText('该 Key 需重新创建后才能复制')
    ).toBeInTheDocument();

    const forbiddenRow = screen
      .getByText('无权限 Key')
      .closest('tr') as HTMLElement;
    fireEvent.click(
      within(forbiddenRow).getByRole('button', { name: '复制' })
    );
    expect(
      await screen.findByText('无权复制该 Key 的完整值')
    ).toBeInTheDocument();
    expect(await screen.findByText(/forbidden/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.mouseDown(
      within(dialog).getByRole('combobox', { name: '分配给成员' })
    );
    expect(await screen.findByText('Second（second@acme.test）')).toBeInTheDocument();
    expect(memberRequests).toHaveLength(2);
    expect(
      memberRequests.map(
        (url) => new URL(url, 'http://x').searchParams.get('page')
      )
    ).toEqual(['1', '2']);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    restoreClipboard();
    errorSpy.mockRestore();
  }
}, 120000);

it('注册/登录遵循 public-config 开关，邀请校验区分网络服务错误并支持重试', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/public-config') {
        return jsonResponse({ ...publicConfig, registration_enabled: false });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const registerView = renderPortal('/register');
  expect(
    await screen.findByText('自助注册暂未开放，请联系平台管理员')
  ).toBeInTheDocument();
  expect(screen.queryByLabelText('邮箱')).not.toBeInTheDocument();
  registerView.unmount();

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/public-config') {
        return jsonResponse({ ...publicConfig, registration_enabled: false });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const loginView = renderPortal('/login');
  expect(await screen.findByText('暂未开放自助注册')).toBeInTheDocument();
  expect(screen.queryByText('立即注册')).not.toBeInTheDocument();
  loginView.unmount();

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.startsWith('/api/portal/v1/auth/registration-info?token=closed')) {
        return jsonResponse({
          type: 'member_invite',
          tenant_name: 'Acme',
          email: 'invite@acme.test',
          expires_at: '2026-12-31T00:00:00Z',
          registration_enabled: false
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  const closedInvite = renderPortal('/register?token=closed');
  expect(await screen.findByText('邀请注册暂未开放')).toBeInTheDocument();
  expect(screen.queryByRole('form', { name: '成员注册表单' })).not.toBeInTheDocument();
  closedInvite.unmount();

  let attempts = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (!url.startsWith('/api/portal/v1/auth/registration-info?token=retry')) {
        throw new Error(`unexpected fetch ${url}`);
      }
      attempts += 1;
      if (attempts === 1) {
        throw new Error('network down');
      }
      if (attempts === 2) {
        return jsonResponse(
          { error: { code: 'internal_error', message: '服务异常' } },
          500
        );
      }
      return jsonResponse({
        type: 'member_invite',
        tenant_name: 'Acme',
        email: 'retry@acme.test',
        expires_at: '2026-12-31T00:00:00Z',
        registration_enabled: true
      });
    })
  );
  const retryView = renderPortal('/register?token=retry');
  expect(await screen.findByText('校验失败，请重试')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /重\s*试/ }));
  await waitFor(() => expect(attempts).toBe(2));
  expect(await screen.findByText('校验失败，请重试')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /重\s*试/ }));
  expect(await screen.findByText('你正在加入租户「Acme」')).toBeInTheDocument();
  expect(attempts).toBe(3);
  expect(screen.getByLabelText('注册邮箱')).toHaveValue('retry@acme.test');
  retryView.unmount();
}, 120000);

it('充值页展示 public-config 收款信息与用户备注，账单页导出 CSV 并释放下载地址', async () => {
  const order = {
    id: 'ro-1',
    amount: 123_450_000,
    currency: 'CNY',
    transfer_ref: 'TR-001',
    status: 'pending',
    remark: '对公转账备注',
    review_remark: '待财务核对',
    submitted_by: 'u-owner',
    submitted_by_name: 'Owner',
    created_at: '2026-12-25T01:00:00Z',
    reviewed_at: null
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(owner);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url === '/api/portal/v1/auth/public-config') {
        return jsonResponse(publicConfig);
      }
      if (url.startsWith('/api/portal/v1/recharge-orders?')) {
        return jsonResponse({ items: [order], total: 1, page: 1, page_size: 10 });
      }
      if (url === '/api/portal/v1/recharge-orders/ro-1') {
        return jsonResponse({ order, attachments: [] });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockResolvedValue();
  const restoreClipboard = stubClipboard(writeText);

  try {
    const rechargeView = renderPortal('/recharge');
    expect(
      await screen.findByRole('heading', { name: '充值' })
    ).toBeInTheDocument();
    expect(await screen.findByText('收款账户信息')).toBeInTheDocument();
    expect(screen.getByText('Acme 科技有限公司')).toBeInTheDocument();
    expect(screen.getByText('招商银行上海分行')).toBeInTheDocument();
    expect(screen.getByText('6222000012345678')).toBeInTheDocument();
    expect(screen.getByText('请在备注中填写租户名称')).toBeInTheDocument();
    expect(
      screen.getByText(
        '仅租户管理员可提交并查看本租户全部充值订单；成员账号无法访问充值页面。'
      )
    ).toBeInTheDocument();
    expect(screen.queryByText(/成员仅可查看本人订单/)).not.toBeInTheDocument();

    const accountCell = screen
      .getByText('6222000012345678')
      .closest('td') as HTMLElement;
    fireEvent.click(within(accountCell).getByRole('button', { name: '复制' }));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith('6222000012345678')
    );

    expect(await screen.findByText('¥123.45')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '查看详情' }));
    expect(await screen.findByText('用户备注')).toBeInTheDocument();
    expect(screen.getByText('对公转账备注')).toBeInTheDocument();
    expect(screen.getAllByText('¥123.45').length).toBeGreaterThanOrEqual(2);
    rechargeView.unmount();
  } finally {
    restoreClipboard();
  }

  let exportUrl = '';
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/portal/v1/usage/models') {
        return jsonResponse({ items: ['gpt-4o'] });
      }
      if (url.startsWith('/api/portal/v1/usage/report/export?')) {
        exportUrl = url;
        return new Response('model,requests\ngpt-4o,1\n', {
          status: 200,
          headers: {
            'Content-Type': 'text/csv',
            'Content-Disposition': 'attachment; filename="usage-report.csv"'
          }
        });
      }
      if (url.startsWith('/api/portal/v1/usage/report?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 10 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');

  const originalCreate = URL.createObjectURL;
  const originalRevoke = URL.revokeObjectURL;
  const createUrl = vi.fn(() => 'blob:mock-export');
  const revokeUrl = vi.fn();
  Object.defineProperty(URL, 'createObjectURL', {
    configurable: true,
    value: createUrl
  });
  Object.defineProperty(URL, 'revokeObjectURL', {
    configurable: true,
    value: revokeUrl
  });
  const clickSpy = vi
    .spyOn(HTMLAnchorElement.prototype, 'click')
    .mockImplementation(() => undefined);
  try {
    renderPortal('/bills');
    expect(
      await screen.findByRole('heading', { name: '用量账单' })
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /导出 CSV/ }));
    await waitFor(() => expect(exportUrl).not.toBe(''));
    const parsed = new URL(exportUrl, 'http://portal.test');
    expect(parsed.pathname).toBe('/api/portal/v1/usage/report/export');
    expect(parsed.searchParams.get('from')).toBeTruthy();
    expect(parsed.searchParams.get('to')).toBeTruthy();
    expect(parsed.searchParams.get('group_by')).toBe('key');
    await waitFor(() => expect(createUrl).toHaveBeenCalledTimes(1));
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(revokeUrl).toHaveBeenCalledWith('blob:mock-export');
    expect(
      await screen.findByText('账单 CSV 已开始下载')
    ).toBeInTheDocument();
  } finally {
    Object.defineProperty(URL, 'createObjectURL', {
      configurable: true,
      value: originalCreate
    });
    Object.defineProperty(URL, 'revokeObjectURL', {
      configurable: true,
      value: originalRevoke
    });
    clickSpy.mockRestore();
  }
}, 120000);

it('请求详情复制失败时提示手动复制', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const requestItem: UsageRequestItem = {
    request_id: 'req-copy-fail',
    tenant_id: 'tenant-1',
    tenant_name: 'Acme',
    key_id: 'key-1',
    key_prefix: 'sk-mf-abc',
    key_name: 'member-key',
    user_id: 'u-member',
    model: 'gpt-4o',
    status: 'success',
    error_class: null,
    http_status: 200,
    prompt_tokens: 10,
    completion_tokens: 5,
    cached_input_tokens: 0,
    cache_write_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: 15,
    cost_micro: 1_000_000,
    currency: 'CNY',
    estimated: false,
    ttft_ms: 100,
    duration_ms: 200,
    attempt_count: 1,
    error_message: '',
    created_at: '2026-12-27T01:00:00Z'
  };
  const detail: UsageRequestDetail = {
    ...requestItem,
    client_ip: '203.0.113.9',
    user_agent: 'agent',
    dropped_fields: [],
    entry_protocol: 'openai_chat',
    items: [],
    fx_effective_rate: null
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return meResponse(member);
      }
      if (url === '/api/portal/v1/wallet') {
        return walletResponse();
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse({ items: [] });
      }
      if (url === '/api/portal/v1/usage/models') {
        return jsonResponse({ items: ['gpt-4o'] });
      }
      if (url.startsWith('/api/portal/v1/usage/requests/req-copy-fail')) {
        return jsonResponse(detail);
      }
      if (url.startsWith('/api/portal/v1/usage/requests?')) {
        return jsonResponse({
          items: [requestItem],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'member-token');
  const writeText = vi
    .fn<(text: string) => Promise<void>>()
    .mockRejectedValue(new Error('denied'));
  const restoreClipboard = stubClipboard(writeText);
  try {
    renderPortal('/requests');
    expect(
      await screen.findByRole('heading', { name: '请求日志' })
    ).toBeInTheDocument();
    const page = document.querySelector<HTMLElement>('.request-log-card') as HTMLElement;
    fireEvent.click(
      await within(page).findByRole('button', { name: '详情' })
    );
    await screen.findByText('调用详情');
    const drawer = document.querySelector<HTMLElement>(
      '.ant-drawer-content'
    ) as HTMLElement;
    const copyButton = drawer.querySelector<HTMLButtonElement>(
      '.usage-detail-copy'
    );
    expect(copyButton).not.toBeNull();
    fireEvent.click(copyButton as HTMLButtonElement);
    expect(
      await screen.findByText('复制失败，请手动复制')
    ).toBeInTheDocument();
    expect(await screen.findByText(/请手动选中文本后复制/)).toBeInTheDocument();
    expect(screen.getAllByText('2026-12-27 09:00:00').length).toBeGreaterThanOrEqual(1);
    expect(errorSpy).not.toHaveBeenCalled();
  } finally {
    restoreClipboard();
    errorSpy.mockRestore();
  }
}, 120000);
