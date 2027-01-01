import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { CredentialEnvelope } from '../api/credentialCrypto';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-portal' }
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

const CHALLENGE_ID = 'BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB';

const rsaKeyPair = globalThis.crypto.subtle.generateKey(
  {
    name: 'RSA-OAEP',
    modulusLength: 2048,
    publicExponent: new Uint8Array([1, 0, 1]),
    hash: 'SHA-256'
  },
  true,
  ['encrypt', 'decrypt']
);

const challengeResponse = async (): Promise<Response> => {
  const pair = await rsaKeyPair;
  const publicKeyJwk = await globalThis.crypto.subtle.exportKey(
    'jwk',
    pair.publicKey
  );
  return jsonResponse({
    challenge_id: CHALLENGE_ID,
    key_id: 'v1',
    algorithm: 'RSA-OAEP-256+A256GCM',
    public_key_jwk: publicKeyJwk,
    expires_at: new Date(Date.now() + 120_000).toISOString()
  });
};

const decodeBase64Url = (value: string): ArrayBuffer => {
  const base64 = value.replace(/-/g, '+').replace(/_/g, '/');
  const padded = base64.padEnd(base64.length + ((4 - (base64.length % 4)) % 4), '=');
  const binary = atob(padded);
  const buffer = new ArrayBuffer(binary.length);
  const bytes = new Uint8Array(buffer);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return buffer;
};

const decryptEnvelope = async (
  envelope: CredentialEnvelope
): Promise<unknown> => {
  const subtle = globalThis.crypto.subtle;
  const pair = await rsaKeyPair;
  const rawKey = await subtle.decrypt(
    { name: 'RSA-OAEP' },
    pair.privateKey,
    decodeBase64Url(envelope.encrypted_key)
  );
  const aesKey = await subtle.importKey(
    'raw',
    rawKey,
    { name: 'AES-GCM' },
    false,
    ['decrypt']
  );
  const plaintext = await subtle.decrypt(
    {
      name: 'AES-GCM',
      iv: decodeBase64Url(envelope.iv),
      additionalData: new TextEncoder().encode(envelope.challenge_id)
    },
    aesKey,
    decodeBase64Url(envelope.ciphertext)
  );
  return JSON.parse(new TextDecoder().decode(plaintext)) as unknown;
};

const setInput = (label: string, value: string) => {
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
};

const isCredentialEnvelope = (value: unknown): value is CredentialEnvelope => {
  if (!value || typeof value !== 'object') {
    return false;
  }
  return (
    'challenge_id' in value &&
    typeof value.challenge_id === 'string' &&
    'key_id' in value &&
    typeof value.key_id === 'string' &&
    'encrypted_key' in value &&
    typeof value.encrypted_key === 'string' &&
    'iv' in value &&
    typeof value.iv === 'string' &&
    'ciphertext' in value &&
    typeof value.ciphertext === 'string'
  );
};

it('租户注册表单校验必填与密码确认，并仅提交加密凭证信封', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  const requests: { url: string; method: string; body?: unknown }[] = [];
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/portal/v1/auth/public-config') {
      return jsonResponse({
        platform_name: 'Model Ferry',
        registration_enabled: true,
        invite_enabled: true,
        recharge_account_name: '',
        recharge_bank_name: '',
        recharge_account_number: '',
        recharge_instructions: ''
      });
    }
    if (url.startsWith('/api/portal/v1/auth/credential-challenge?purpose=tenant_register')) {
      return challengeResponse();
    }
    if (url === '/api/portal/v1/auth/register/tenant' && method === 'POST') {
      return jsonResponse({ tenant_id: 'tenant-1', user_id: 'user-1' }, 201);
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderPortal('/register');
  expect(
    await screen.findByRole('button', { name: '注册租户' })
  ).toBeInTheDocument();

  expect(screen.queryByLabelText('公司名称')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '注册租户' }));
  expect(await screen.findByText('请输入显示名称')).toBeInTheDocument();
  expect(await screen.findByText('请输入邮箱')).toBeInTheDocument();
  expect(await screen.findByText('请输入邮箱验证码')).toBeInTheDocument();
  expect(await screen.findByText('请输入密码')).toBeInTheDocument();

  setInput('显示名称', 'Owner');
  setInput('邮箱', 'owner@acme.test');
  setInput('邮箱验证码', '123456');
  setInput('密码', 'Secret#2026');
  setInput('确认密码', 'Secret#2027');
  fireEvent.click(screen.getByRole('button', { name: '注册租户' }));
  expect(await screen.findByText('两次输入的密码不一致')).toBeInTheDocument();

  setInput('确认密码', 'Secret#2026');
  fireEvent.click(screen.getByRole('button', { name: '注册租户' }));

  expect(await screen.findByRole('heading', { name: '登录 Model Ferry' })).toBeInTheDocument();

  const registerRequest = requests.find(
    (request) => request.url === '/api/portal/v1/auth/register/tenant'
  );
  expect(registerRequest?.method).toBe('POST');
  const body = registerRequest?.body as Record<string, unknown>;
  expect(body).toMatchObject({
    email: 'owner@acme.test',
    display_name: 'Owner',
    email_code: '123456'
  });
  expect(body).not.toHaveProperty('name');
  expect(body).not.toHaveProperty('password');
  expect(JSON.stringify(body)).not.toContain('Secret#2026');
  expect(
    await decryptEnvelope(body.credential as CredentialEnvelope)
  ).toEqual({ password: 'Secret#2026' });
}, 60000);

it('门户登录成功默认进入仪表盘 /usage', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/portal/v1/auth/public-config') {
      return jsonResponse({
        platform_name: 'Model Ferry',
        registration_enabled: true,
        invite_enabled: true,
        recharge_account_name: '',
        recharge_bank_name: '',
        recharge_account_number: '',
        recharge_instructions: ''
      });
    }
    if (
      url.startsWith(
        '/api/portal/v1/auth/credential-challenge?purpose=portal_login'
      )
    ) {
      return challengeResponse();
    }
    if (url === '/api/portal/v1/auth/login' && method === 'POST') {
      return jsonResponse({
        token: 'member-token',
        expires_at: '2026-12-31T00:00:00Z',
        user: {
          id: 'u-member',
          email: 'member@acme.test',
          display_name: 'Member',
          role: 'member',
          tenant_id: 'tenant-1',
          tenant_name: 'Acme'
        }
      });
    }
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-member',
          email: 'member@acme.test',
          display_name: 'Member',
          role: 'member',
          tenant_id: 'tenant-1'
        },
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
    if (url.startsWith('/api/portal/v1/usage/requests?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    if (url.startsWith('/api/portal/v1/usage/report?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    if (url.startsWith('/api/portal/v1/keys?')) {
      return jsonResponse({ items: [], total: 1, page: 1, page_size: 1 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderPortal('/login');
  setInput('邮箱', 'member@acme.test');
  setInput('密码', 'Secret#2026');
  fireEvent.click(screen.getByRole('button', { name: /登录/ }));

  expect(
    await screen.findByRole('heading', { name: '仪表盘' })
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('门户支持邮箱验证码登录并进入仪表盘', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body =
      typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (
      url === '/api/portal/v1/auth/email-verification/send' &&
      method === 'POST'
    ) {
      return jsonResponse({ expires_in: 600 });
    }
    if (url === '/api/portal/v1/auth/login/email-code' && method === 'POST') {
      return jsonResponse({
        token: 'member-token',
        expires_at: '2026-12-31T00:00:00Z',
        user: {
          id: 'u-member',
          email: 'member@acme.test',
          display_name: 'Member',
          role: 'member',
          tenant_id: 'tenant-1',
          tenant_name: 'Acme'
        }
      });
    }
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-member',
          email: 'member@acme.test',
          display_name: 'Member',
          role: 'member',
          tenant_id: 'tenant-1'
        },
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
    if (url.startsWith('/api/portal/v1/usage/requests?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 10 });
    }
    if (url.startsWith('/api/portal/v1/usage/report?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 10 });
    }
    if (url.startsWith('/api/portal/v1/keys?')) {
      return jsonResponse({ items: [], total: 1, page: 1, page_size: 1 });
    }
    if (url === '/api/portal/v1/auth/public-config') {
      return jsonResponse({
        platform_name: 'Model Ferry',
        registration_enabled: true,
        invite_enabled: true,
        recharge_account_name: '',
        recharge_bank_name: '',
        recharge_account_number: '',
        recharge_instructions: ''
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderPortal('/login');
  fireEvent.click(screen.getByText('验证码登录'));
  setInput('邮箱', 'member@acme.test');
  fireEvent.click(screen.getByRole('button', { name: '发送验证码' }));
  expect(
    await screen.findByText('验证码已发送，请查收邮箱（10 分钟内有效）')
  ).toBeInTheDocument();
  expect(
    requests.find(
      (request) =>
        request.url === '/api/portal/v1/auth/email-verification/send'
    )
  ).toEqual({
    url: '/api/portal/v1/auth/email-verification/send',
    method: 'POST',
    body: { purpose: 'portal_login', email: 'member@acme.test' }
  });

  setInput('邮箱验证码', '123456');
  fireEvent.click(screen.getByRole('button', { name: /登录/ }));

  expect(
    await screen.findByRole('heading', { name: '仪表盘' })
  ).toBeInTheDocument();
  expect(
    requests.find(
      (request) => request.url === '/api/portal/v1/auth/login/email-code'
    )?.body
  ).toEqual({ email: 'member@acme.test', email_code: '123456' });
  expect(
    requests.some((request) =>
      request.url.startsWith('/api/portal/v1/auth/credential-challenge')
    )
  ).toBe(false);
}, 60000);

it('本地调试发送验证码只落库并返回开发验证码', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/portal/v1/auth/public-config') {
      return jsonResponse({
        platform_name: 'Model Ferry',
        registration_enabled: true,
        invite_enabled: true,
        recharge_account_name: '',
        recharge_bank_name: '',
        recharge_account_number: '',
        recharge_instructions: ''
      });
    }
    if (
      url === '/api/portal/v1/auth/email-verification/send' &&
      method === 'POST'
    ) {
      return jsonResponse({ expires_in: 600, dev_code: '654321' });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  renderPortal('/register');

  await screen.findByLabelText('邮箱');
  setInput('邮箱', 'owner@acme.test');
  fireEvent.click(screen.getByRole('button', { name: '发送验证码' }));

  expect(
    await screen.findByText('开发环境验证码已写入数据库')
  ).toBeInTheDocument();
  expect(screen.getByText(/验证码：654321/)).toBeInTheDocument();
  expect(
    requests.find(
      (request) =>
        request.url === '/api/portal/v1/auth/email-verification/send'
    )
  ).toEqual({
    url: '/api/portal/v1/auth/email-verification/send',
    method: 'POST',
    body: { purpose: 'tenant_register', email: 'owner@acme.test' }
  });
  expect(await screen.findByRole('button', { name: '60s 后重发' })).toBeDisabled();
}, 60000);

it('租户所有者可在个人中心维护公司信息并刷新顶栏租户名', async () => {
  let profile = {
    name: 't-abcd1234',
    slug: 't-abcd1234',
    contact_email: null as string | null,
    contact_phone: null as string | null
  };
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-owner',
          email: 'owner@acme.test',
          display_name: 'Owner',
          role: 'owner',
          tenant_id: 'tenant-1'
        },
        tenant: {
          id: 'tenant-1',
          ...profile,
          status: 'active'
        }
      });
    }
    if (url === '/api/portal/v1/wallet') {
      return jsonResponse({
        balance: 0,
        currency: 'CNY',
        updated_at: '2026-12-25T06:00:00Z'
      });
    }
    if (url === '/api/portal/v1/tenant/profile' && method === 'PUT') {
      profile = {
        name: String(body.name),
        slug: String(body.slug),
        contact_email: (body.contact_email as string | undefined) ?? null,
        contact_phone: (body.contact_phone as string | undefined) ?? null
      };
      return jsonResponse({ id: 'tenant-1', ...profile, status: 'active' });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/profile');
  expect(await screen.findByText('管理员信息')).toBeInTheDocument();
  expect(screen.queryByText('t-abcd1234')).not.toBeInTheDocument();
  expect(screen.queryByText('公司信息')).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /编辑公司信息/ }));
  expect(await screen.findByLabelText('公司名称')).toHaveValue('t-abcd1234');

  setInput('公司名称', 'Acme 科技');
  setInput('联系人邮箱', 'ops@acme.test');
  setInput('联系电话', '021-12345678');
  fireEvent.click(screen.getByRole('button', { name: /保\s*存/ }));

  expect(await screen.findByText('公司信息已更新')).toBeInTheDocument();
  expect(screen.getByText('公司信息')).toBeInTheDocument();
  expect((await screen.findAllByText('Acme 科技')).length).toBeGreaterThan(0);
  expect(screen.getByText('ops@acme.test')).toBeInTheDocument();
  expect(screen.getByText('021-12345678')).toBeInTheDocument();
  const updateRequest = requests.find(
    (request) => request.url === '/api/portal/v1/tenant/profile'
  );
  expect(updateRequest?.method).toBe('PUT');
  expect(updateRequest?.body).toEqual({
    name: 'Acme 科技',
    slug: 't-abcd1234',
    contact_email: 'ops@acme.test',
    contact_phone: '021-12345678'
  });
}, 60000);

it('门户个人中心和账号菜单均可修改密码，提交加密凭证后强制重新登录', async () => {
  const requests: { url: string; method: string; body?: unknown }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-owner',
          email: 'owner@acme.test',
          display_name: 'Owner',
          role: 'owner',
          tenant_id: 'tenant-1'
        },
        tenant: {
          id: 'tenant-1',
          name: 'Acme',
          slug: 'acme',
          status: 'active',
          contact_email: null,
          contact_phone: null
        }
      });
    }
    if (url === '/api/portal/v1/wallet') {
      return jsonResponse({
        balance: 0,
        currency: 'CNY',
        updated_at: '2026-12-25T06:00:00Z'
      });
    }
    if (
      url.startsWith(
        '/api/portal/v1/auth/credential-challenge?purpose=change_password'
      )
    ) {
      return challengeResponse();
    }
    if (url === '/api/portal/v1/auth/change-password' && method === 'POST') {
      return new Response(null, { status: 204 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/profile');
  expect(await screen.findByText('管理员信息')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /修改密码/ }));
  expect(await screen.findByLabelText('当前密码')).toBeInTheDocument();
  setInput('当前密码', 'Old#2026');
  setInput('新密码', 'New#2026');
  setInput('确认新密码', 'New#2026');
  fireEvent.click(screen.getByRole('button', { name: /确认修改/ }));

  expect(await screen.findByText('密码修改成功')).toBeInTheDocument();
  expect(
    await screen.findByRole('heading', { name: '登录 Model Ferry' })
  ).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_portal_token')).toBeNull();
  const changeRequest = requests.find(
    (request) =>
      request.url === '/api/portal/v1/auth/change-password' &&
      request.method === 'POST'
  );
  expect(changeRequest).toBeTruthy();
  expect(
    requests.some((request) =>
      request.url.startsWith(
        '/api/portal/v1/auth/credential-challenge?purpose=change_password'
      )
    )
  ).toBe(true);
  const changeBody = changeRequest?.body;
  const envelope =
    changeBody && typeof changeBody === 'object' && 'credential' in changeBody
      ? changeBody.credential
      : null;
  expect(isCredentialEnvelope(envelope)).toBe(true);
  if (!isCredentialEnvelope(envelope)) {
    throw new Error('missing credential envelope');
  }
  expect(await decryptEnvelope(envelope)).toEqual({
    current_password: 'Old#2026',
    new_password: 'New#2026'
  });
}, 60000);

it('邀请链接有效时预填只读邮箱，无效时提示并隐藏表单', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url.startsWith('/api/portal/v1/auth/registration-info?token=good-token')) {
      return jsonResponse({
        type: 'member_invite',
        tenant_name: 'Acme',
        email: 'new@acme.test',
        expires_at: '2026-12-31T00:00:00Z'
      });
    }
    if (url.startsWith('/api/portal/v1/auth/registration-info?token=bad-token')) {
      return jsonResponse(
        { error: { code: 'invalid_request', message: '邀请无效' } },
        400
      );
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  const first = renderPortal('/register?token=good-token');
  expect(await screen.findByText('你正在加入租户「Acme」')).toBeInTheDocument();
  const emailInput = screen.getByLabelText('注册邮箱');
  expect(emailInput).toHaveValue('new@acme.test');
  expect(emailInput).toBeDisabled();
  first.unmount();

  renderPortal('/register?token=bad-token');
  expect(
    await screen.findByText('邀请链接无效或已过期，请联系租户管理员重新生成')
  ).toBeInTheDocument();
  expect(screen.queryByRole('form', { name: '成员注册表单' })).not.toBeInTheDocument();
});

it('owner 可生成邀请链接并复制，member 访问成员管理提示无权限且不请求数据', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText }
  });

  const inviteUrl = 'http://127.0.0.1:5174/register?token=tok-1';
  const ownerRequests: string[] = [];
  let currentRole: 'owner' | 'member' = 'owner';
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    ownerRequests.push(`${method} ${url}`);
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: currentRole === 'owner' ? 'u-owner' : 'u-member',
          email: currentRole === 'owner' ? 'owner@acme.test' : 'member@acme.test',
          display_name: currentRole === 'owner' ? 'Owner' : 'Member',
          role: currentRole,
          tenant_id: 'tenant-1'
        },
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
    if (url.startsWith('/api/portal/v1/tenant/members?')) {
      return jsonResponse({
        items: [
          {
            id: 'u-owner',
            email: 'owner@acme.test',
            display_name: 'Owner',
            role: 'owner',
            status: 'active',
            registered_at: '2026-12-24T01:00:00Z',
            last_login_at: '2026-12-24T02:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url.startsWith('/api/portal/v1/tenant/member-invites?') && method === 'GET') {
      return jsonResponse({
        items: [
          {
            id: 'inv-1',
            email: 'pending@acme.test',
            status: 'pending',
            expires_at: '2026-12-31T00:00:00Z',
            accepted_by: null,
            accepted_at: null,
            created_at: '2026-12-24T01:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url === '/api/portal/v1/tenant/member-invites' && method === 'POST') {
      return jsonResponse(
        {
          id: 'inv-new',
          email: 'new@acme.test',
          token: 'tok-1',
          url: inviteUrl,
          expires_at: '2026-12-31T00:00:00Z'
        },
        201
      );
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  const first = renderPortal('/members');
  expect(await screen.findByText('pending@acme.test')).toBeInTheDocument();
  expect(screen.getByText('待接受')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /邀请成员/ }));
  setInput('成员邮箱', 'new@acme.test');
  fireEvent.click(screen.getByRole('button', { name: '生成邀请链接' }));

  expect(await screen.findByText('邀请链接已生成')).toBeInTheDocument();
  expect(screen.getByLabelText('邀请链接')).toHaveValue(inviteUrl);
  fireEvent.click(screen.getByRole('button', { name: /复制/ }));
  await waitFor(() => expect(writeText).toHaveBeenCalledWith(inviteUrl));
  first.unmount();

  currentRole = 'member';
  ownerRequests.length = 0;
  window.localStorage.setItem('mf_portal_token', 'member-token');
  renderPortal('/members');
  expect(await screen.findByText('仅租户管理员可访问成员管理')).toBeInTheDocument();
  expect(
    ownerRequests.some((request) => request.includes('/tenant/members'))
  ).toBe(false);
}, 60000);
