import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import dayjs from 'dayjs';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { AdminUserRecord } from '../api/admin-users';
import {
  createAdminUserRequest,
  resetAdminUserPasswordRequest
} from '../api/admin-users';
import type { CredentialEnvelope } from '../api/credentialCrypto';
import { encryptCredential } from '../api/credentialCrypto';
import { createAppQueryClient, AppProviders } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 5000 });

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'Admin@Example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-24T01:00:00Z'
};

const emptyUsageOverview = {
  requests: 0,
  success_count: 0,
  error_count: 0,
  canceled_count: 0,
  success_rate: 0,
  prompt_tokens: 0,
  completion_tokens: 0,
  total_tokens: 0,
  cost_micro: 0,
  upstream_cost_micro: 0,
  profit_micro: 0,
  avg_ttft_ms: 0,
  avg_duration_ms: 0,
  days: []
};

const emptySettingsResponse = {
  items: [
    {
      key: 'platform_name',
      value: '模渡',
      type: 'string',
      description: '平台显示名称',
      default_value: '模渡',
      updated_by: null,
      updated_at: null
    },
    {
      key: 'portal_registration_enabled',
      value: true,
      type: 'boolean',
      description: '门户注册开关',
      default_value: true,
      updated_by: null,
      updated_at: null
    },
    {
      key: 'portal_invite_enabled',
      value: true,
      type: 'boolean',
      description: '成员邀请开关',
      default_value: true,
      updated_by: null,
      updated_at: null
    }
  ]
};

const jsonResponse = (
  body: unknown,
  status = 200,
  requestId = 'req-test'
): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json',
      'x-request-id': requestId
    }
  });

const renderApp = (
  initialEntry: string,
  queryClient = createAppQueryClient()
) => ({
  queryClient,
  ...render(
    <MemoryRouter
      initialEntries={[initialEntry]}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={queryClient}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  )
});

const CHALLENGE_ID = 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';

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

const challengeResponse = async (purpose: string): Promise<Response> => {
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
    expires_at: new Date(Date.now() + 120_000).toISOString(),
    purpose
  });
};

const challengePurpose = (url: string): string | null => {
  if (!url.startsWith('/api/admin/v1/auth/credential-challenge?')) {
    return null;
  }
  return new URL(url, 'http://localhost').searchParams.get('purpose');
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
  envelope: CredentialEnvelope,
  privateKey: CryptoKey,
  challengeId = envelope.challenge_id
): Promise<unknown> => {
  const subtle = globalThis.crypto.subtle;
  const rawKey = await subtle.decrypt(
    { name: 'RSA-OAEP' },
    privateKey,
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
      additionalData: new TextEncoder().encode(challengeId)
    },
    aesKey,
    decodeBase64Url(envelope.ciphertext)
  );
  return JSON.parse(new TextDecoder().decode(plaintext)) as unknown;
};

it('登录失败提示后端错误，随后成功写入 token 并进入仪表盘', async () => {
  const user = userEvent.setup();
  const loginBodies: {
    identifier: string;
    credential: CredentialEnvelope;
  }[] = [];
  let loginAttempts = 0;
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (challengePurpose(url) === 'login') {
      return challengeResponse('login');
    }
    if (url === '/api/admin/v1/auth/login' && method === 'POST') {
      const body = JSON.parse(String(init?.body)) as {
        identifier: string;
        credential: CredentialEnvelope;
      };
      loginBodies.push(body);
      loginAttempts += 1;
      if (loginAttempts === 1) {
        return jsonResponse(
          {
            error: {
              code: 'invalid_credentials',
              message: '用户名或密码错误',
              request_id: 'req-login-failed'
            }
          },
          401,
          'req-login-failed'
        );
      }
      return jsonResponse({
        access_token: 'token-login-success',
        token_type: 'Bearer',
        expires_in: 28800,
        user: adminUser
      });
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    if (url === '/api/admin/v1/settings') {
      return jsonResponse(emptySettingsResponse);
    }
    if (url.startsWith('/api/admin/v1/audit-logs?')) {
      return jsonResponse({
        items: [
          {
            id: 'audit-1',
            actor_type: 'admin',
            actor_id: 'admin-1',
            actor_name: '平台管理员',
            action: 'login_success',
            target_type: 'admin_user',
            target_id: 'admin-1',
            detail: null,
            request_id: 'req-login-failed',
            ip_address: '127.0.0.1',
            created_at: '2026-12-24T01:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 6
      });
    }
    if (url.startsWith('/api/admin/v1/recharge-orders')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/login');
  await user.type(screen.getByLabelText('账号'), 'admin');
  await user.type(screen.getByLabelText('密码'), 'wrong-password');
  await user.click(screen.getByRole('button', { name: /登\s*录/ }));

  expect(await screen.findByText('用户名或密码错误')).toBeInTheDocument();
  expect(
    screen.getByText(/错误码：invalid_credentials.*请求 ID：req-login-failed/)
  ).toBeInTheDocument();
  expect(screen.getByRole('button', { name: /登\s*录/ })).toBeEnabled();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();

  await user.clear(screen.getByLabelText('密码'));
  await user.type(screen.getByLabelText('密码'), 'correct-password');
  await user.click(screen.getByRole('button', { name: /登\s*录/ }));

  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBe(
    'token-login-success'
  );
  expect(await screen.findByText('管理员登录成功')).toBeInTheDocument();
  await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(9));
  const calledUrls = fetchMock.mock.calls.map(([url]) => String(url));
  expect(calledUrls.slice(0, 4)).toEqual([
    '/api/admin/v1/auth/credential-challenge?purpose=login',
    '/api/admin/v1/auth/login',
    '/api/admin/v1/auth/credential-challenge?purpose=login',
    '/api/admin/v1/auth/login'
  ]);
  const overviewUrl = calledUrls.find((url) =>
    /^\/api\/admin\/v1\/usage\/overview\?from=.+&to=/.test(url)
  );
  expect(overviewUrl).toBeTruthy();
  const overviewParams = new URL(
    overviewUrl as string,
    'http://localhost'
  ).searchParams;
  expect(overviewParams.get('from')).toBeTruthy();
  expect(overviewParams.get('to')).toBeTruthy();
  expect(
    new Date(overviewParams.get('to') as string).getTime() -
      new Date(overviewParams.get('from') as string).getTime()
  ).toBeGreaterThan(6 * 24 * 60 * 60 * 1000);
  expect(calledUrls).toContain('/api/admin/v1/settings');
  expect(
    calledUrls.some((url) => url.startsWith('/api/admin/v1/audit-logs?'))
  ).toBe(true);

  expect(loginBodies).toHaveLength(2);
  expect(loginBodies[0].identifier).toBe('admin');
  expect(loginBodies[0]).not.toHaveProperty('password');
  expect(loginBodies[1]).not.toHaveProperty('password');
  expect(JSON.stringify(loginBodies[0])).not.toContain('wrong-password');
  expect(JSON.stringify(loginBodies[1])).not.toContain('correct-password');
  const pair = await rsaKeyPair;
  expect(
    await decryptEnvelope(loginBodies[0].credential, pair.privateKey)
  ).toEqual({ password: 'wrong-password' });
  expect(
    await decryptEnvelope(loginBodies[1].credential, pair.privateKey)
  ).toEqual({ password: 'correct-password' });
}, 60000);

it('未登录守卫重定向登录页，已有 token 时通过 /auth/me 恢复并离开登录页', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', fetchMock);

  const first = renderApp('/');
  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(screen.getByLabelText('密码')).toBeInTheDocument();
  expect(fetchMock).not.toHaveBeenCalled();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
  first.unmount();

  window.localStorage.setItem('mf_admin_token', 'token-restored');
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    if (url === '/api/admin/v1/settings') {
      return jsonResponse(emptySettingsResponse);
    }
    if (url.startsWith('/api/admin/v1/audit-logs?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 6 });
    }
    if (url.startsWith('/api/admin/v1/recharge-orders')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  renderApp('/login');

  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(screen.getByText('Admin@Example.com')).toBeInTheDocument();
  expect(await screen.findByText('暂无操作记录')).toBeInTheDocument();
  await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(6));
  const [url, init] = fetchMock.mock.calls[0];
  expect(url).toBe('/api/admin/v1/auth/me');
  expect(init?.method).toBe('GET');
  expect(new Headers(init?.headers).get('Authorization')).toBe(
    'Bearer token-restored'
  );
});

it('退出登录携带 Bearer 并清理 token、用户与查询缓存后回到登录页', async () => {
  const user = userEvent.setup();
  window.localStorage.setItem('mf_admin_token', 'token-logout');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    if (url === '/api/admin/v1/settings') {
      return jsonResponse(emptySettingsResponse);
    }
    if (url.startsWith('/api/admin/v1/audit-logs?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 6 });
    }
    if (url === '/api/admin/v1/auth/logout' && method === 'POST') {
      return new Response(null, { status: 204 });
    }
    if (url.startsWith('/api/admin/v1/recharge-orders')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  const queryClient = createAppQueryClient();
  queryClient.setQueryData(['cache-probe'], { cached: true });
  renderApp('/', queryClient);

  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(queryClient.getQueryData(['cache-probe'])).toEqual({ cached: true });
  await user.click(
    screen.getByRole('button', { name: /账号菜单：平台管理员/ })
  );
  await user.click(await screen.findByRole('menuitem', { name: /退出登录/ }));

  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
  expect(queryClient.getQueryCache().getAll()).toHaveLength(0);
  expect(queryClient.getMutationCache().getAll()).toHaveLength(0);
  await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(7));

  const logoutCall = fetchMock.mock.calls.find(
    ([url]) => String(url) === '/api/admin/v1/auth/logout'
  );
  expect(logoutCall).toBeTruthy();
  const [, init] = logoutCall as [RequestInfo | URL, RequestInit | undefined];
  expect(init?.method).toBe('POST');
  expect(new Headers(init?.headers).get('Authorization')).toBe(
    'Bearer token-logout'
  );
});

const regularAdminUser = {
  ...adminUser,
  id: 'ops-1',
  username: 'ops',
  email: 'ops@example.com',
  display_name: '运营管理员',
  role: 'admin'
};

const superAdminUser = {
  ...adminUser,
  id: 'bob-1',
  username: 'bob',
  email: 'bob@example.com',
  display_name: 'Bob',
  role: 'super_admin'
};

const aliceRecord: AdminUserRecord = {
  id: 'alice-1',
  username: 'alice',
  email: 'alice@example.com',
  display_name: 'Alice',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-20T10:00:00Z',
  updated_at: '2026-12-21T12:30:00Z'
};

const bobRecord: AdminUserRecord = {
  id: 'bob-1',
  username: 'bob',
  email: 'bob@example.com',
  display_name: 'Bob',
  role: 'super_admin',
  status: 'active',
  created_at: '2026-12-20T11:00:00Z',
  updated_at: '2026-12-20T11:00:00Z'
};

const memberRecords = Array.from(
  { length: 20 },
  (_, index): AdminUserRecord => {
    const suffix = String(index + 3).padStart(2, '0');
    return {
      id: `member-${suffix}`,
      username: `member${suffix}`,
      email: `member${suffix}@example.com`,
      display_name: `成员${suffix}`,
      role: 'admin',
      status: 'active',
      created_at: '2026-12-18T08:00:00Z',
      updated_at: '2026-12-18T08:00:00Z'
    };
  }
);

it('管理员账号菜单仅超级管理员可见，普通管理员直访显示 403 且未登录跳转登录页', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-regular');
  const regularFetch = vi.fn<typeof fetch>();
  regularFetch.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', regularFetch);

  const first = renderApp('/admin-users');
  expect(await screen.findByText('仅超级管理员可访问')).toBeInTheDocument();
  expect(document.title).toContain('无权访问');
  const forbiddenBreadcrumb = screen.getByLabelText('面包屑');
  expect(
    within(forbiddenBreadcrumb).getByText('无权访问')
  ).toBeInTheDocument();
  expect(
    within(forbiddenBreadcrumb).queryByText('管理员账号')
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  expect(
    regularFetch.mock.calls.some(([url]) =>
      String(url).startsWith('/api/admin/v1/admin-users')
    )
  ).toBe(false);
  first.unmount();

  window.localStorage.clear();
  const unauthFetch = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', unauthFetch);
  const second = renderApp('/admin-users');
  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(unauthFetch).not.toHaveBeenCalled();
  second.unmount();

  window.localStorage.clear();
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const superFetch = vi.fn<typeof fetch>();
  superFetch.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url.startsWith('/api/admin/v1/admin-users?')) {
      return jsonResponse({
        items: [aliceRecord],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', superFetch);

  renderApp('/');
  expect(await screen.findByText('用量概览（近 7 天）')).toBeInTheDocument();
  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  const systemTitle = within(sidebar)
    .getByText('系统')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  if (!systemTitle) {
    throw new Error('missing system submenu title');
  }
  if (systemTitle.getAttribute('aria-expanded') === 'false') {
    fireEvent.click(systemTitle);
  }
  const menuItem = await within(sidebar).findByRole('menuitem', {
    name: /管理员账号/
  });
  fireEvent.click(menuItem);
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(
    superFetch.mock.calls.some(
      ([url]) =>
        String(url) === '/api/admin/v1/admin-users?page=1&page_size=10'
    )
  ).toBe(true);
});

it('超级管理员可搜索分页并查看空态', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const records: AdminUserRecord[] = [
    aliceRecord,
    bobRecord,
    ...memberRecords
  ];
  const listUrls: string[] = [];

  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url.startsWith('/api/admin/v1/admin-users?')) {
      listUrls.push(url);
      const parsed = new URL(url, 'http://localhost');
      const page = Number(parsed.searchParams.get('page') ?? '1');
      const pageSize = Number(parsed.searchParams.get('page_size') ?? '10');
      const keyword = (parsed.searchParams.get('keyword') ?? '').toLowerCase();
      const visible = records.filter((item) => item.username !== 'admin');
      const filtered = keyword
        ? visible.filter((item) =>
            `${item.username} ${item.email} ${item.display_name ?? ''}`
              .toLowerCase()
              .includes(keyword)
          )
        : visible;
      const start = (page - 1) * pageSize;
      return jsonResponse({
        items: filtered.slice(start, start + pageSize),
        total: filtered.length,
        page,
        page_size: pageSize
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/admin-users');
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(listUrls[0]).toBe('/api/admin/v1/admin-users?page=1&page_size=10');
  expect(screen.getAllByText('管理员').length).toBeGreaterThan(0);
  expect(screen.getByText('超级管理员')).toBeInTheDocument();
  expect(
    screen.getByText(
      dayjs('2026-12-20T10:00:00Z').format('YYYY-MM-DD HH:mm:ss')
    )
  ).toBeInTheDocument();
  expect(
    screen.getByText(
      dayjs('2026-12-21T12:30:00Z').format('YYYY-MM-DD HH:mm:ss')
    )
  ).toBeInTheDocument();
  expect(screen.queryByText(/password_hash/)).not.toBeInTheDocument();
  expect(screen.queryByText('member11')).not.toBeInTheDocument();

  fireEvent.click(screen.getByTitle('2'));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe('/api/admin/v1/admin-users?page=2&page_size=10')
  );
  expect(await screen.findByText('member11')).toBeInTheDocument();
  fireEvent.click(screen.getByTitle('1'));
  expect(await screen.findByText('alice')).toBeInTheDocument();

  const searchInput = screen.getByLabelText('搜索管理员账号');
  fireEvent.change(searchInput, { target: { value: 'ali' } });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe(
      '/api/admin/v1/admin-users?page=1&page_size=10&keyword=ali'
    )
  );
  expect(await screen.findByText('alice')).toBeInTheDocument();
  expect(screen.queryByText('bob')).not.toBeInTheDocument();

  fireEvent.change(searchInput, { target: { value: 'zzz' } });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  expect(await screen.findByText('暂无管理员账号')).toBeInTheDocument();
});

it('管理员创建成功后清空关键字过滤并显示新账号', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const carolRecord: AdminUserRecord = {
    id: 'carol-1',
    username: 'carol',
    email: 'carol@example.com',
    display_name: 'Carol',
    role: 'admin',
    status: 'active',
    created_at: '2026-12-22T01:00:00Z',
    updated_at: '2026-12-22T01:00:00Z'
  };
  const listUrls: string[] = [];
  const createBodies: { credential: CredentialEnvelope }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const purpose = challengePurpose(url);
    if (purpose) {
      return challengeResponse(purpose);
    }
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url.startsWith('/api/admin/v1/admin-users?') && method === 'GET') {
      listUrls.push(url);
      const parsed = new URL(url, 'http://localhost');
      const keyword = (parsed.searchParams.get('keyword') ?? '').toLowerCase();
      const items = keyword
        ? [aliceRecord].filter((item) =>
            `${item.username} ${item.email} ${item.display_name ?? ''}`
              .toLowerCase()
              .includes(keyword)
          )
        : [aliceRecord, carolRecord];
      return jsonResponse({
        items,
        total: items.length,
        page: 1,
        page_size: 20
      });
    }
    if (url === '/api/admin/v1/admin-users' && method === 'POST') {
      createBodies.push(
        JSON.parse(String(init?.body)) as { credential: CredentialEnvelope }
      );
      return jsonResponse(carolRecord, 201);
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/admin-users');
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  const searchInput = screen.getByLabelText('搜索管理员账号');
  fireEvent.change(searchInput, { target: { value: 'ali' } });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe(
      '/api/admin/v1/admin-users?page=1&page_size=10&keyword=ali'
    )
  );
  expect(screen.queryByText('carol@example.com')).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新增管理员' }));
  const dialog = within(await screen.findByRole('dialog'));
  fireEvent.change(dialog.getByLabelText('用户名'), {
    target: { value: 'carol' }
  });
  fireEvent.change(dialog.getByLabelText('邮箱'), {
    target: { value: 'carol@example.com' }
  });
  fireEvent.change(dialog.getByLabelText('显示名称'), {
    target: { value: 'Carol' }
  });
  fireEvent.change(dialog.getByLabelText('初始密码'), {
    target: { value: 'Init#2026' }
  });
  fireEvent.mouseDown(dialog.getByRole('combobox', { name: '角色' }));
  const roleOptions = await screen.findAllByTitle('管理员');
  const roleOption =
    roleOptions.find((element) =>
      element.classList.contains('ant-select-item-option')
    ) ?? roleOptions[0];
  fireEvent.click(roleOption);
  fireEvent.click(dialog.getByRole('button', { name: '创建管理员' }));

  await waitFor(() => expect(createBodies).toHaveLength(1));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe('/api/admin/v1/admin-users?page=1&page_size=10')
  );
  expect(searchInput).toHaveValue('');
  expect(await screen.findByText('carol@example.com')).toBeInTheDocument();
}, 60000);

it('普通管理员可从顶栏修改密码并强制重新登录', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-ops');
  const changeBodies: { credential: CredentialEnvelope }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    if (challengePurpose(url) === 'change_password') {
      return challengeResponse('change_password');
    }
    if (url === '/api/admin/v1/auth/change-password' && method === 'POST') {
      changeBodies.push(
        JSON.parse(String(init?.body)) as { credential: CredentialEnvelope }
      );
      return new Response(null, { status: 204 });
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  fireEvent.click(
    screen.getByRole('button', { name: /账号菜单：运营管理员/ })
  );
  fireEvent.click(
    await screen.findByRole('menuitem', { name: /修改密码/ })
  );

  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByLabelText('当前密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('新密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('确认新密码')).toHaveAttribute(
    'type',
    'password'
  );
  fireEvent.change(within(dialog).getByLabelText('当前密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('新密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  expect(
    await within(dialog).findByText('新密码不能与当前密码相同')
  ).toBeInTheDocument();
  expect(changeBodies).toHaveLength(0);

  fireEvent.change(within(dialog).getByLabelText('新密码'), {
    target: { value: 'NewPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'OtherPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  expect(
    await within(dialog).findByText('两次输入的密码不一致')
  ).toBeInTheDocument();
  expect(changeBodies).toHaveLength(0);

  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'NewPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  await waitFor(() => expect(changeBodies).toHaveLength(1));
  expect(changeBodies[0]).not.toHaveProperty('current_password');
  expect(changeBodies[0]).not.toHaveProperty('new_password');
  expect(JSON.stringify(changeBodies[0])).not.toContain('OldPass#2026');
  expect(JSON.stringify(changeBodies[0])).not.toContain('NewPass#2026');
  const pair = await rsaKeyPair;
  expect(
    await decryptEnvelope(changeBodies[0].credential, pair.privateKey)
  ).toEqual({
    current_password: 'OldPass#2026',
    new_password: 'NewPass#2026'
  });
  expect(await screen.findByText('密码修改成功')).toBeInTheDocument();
  expect(
    await screen.findByRole('heading', { name: '登录 Model Ferry' })
  ).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
  expect(
    fetchMock.mock.calls.map(([url]) => String(url))
  ).not.toContain('/api/admin/v1/auth/logout');
  expect(Object.keys(window.localStorage)).toEqual([]);
}, 60000);

it('超级管理员侧栏分组、面包屑、页面搜索与通知空态', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url === '/api/admin/v1/admin-users?page=1&page_size=10') {
      return jsonResponse({
        items: [aliceRecord],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(await screen.findByText('用量概览（近 7 天）')).toBeInTheDocument();

  const sidebar = screen.getByRole('menu', { name: '管理端导航' });
  expect(within(sidebar).getByText('工作台')).toBeInTheDocument();
  expect(within(sidebar).getByText('租户')).toBeInTheDocument();
  expect(within(sidebar).queryByText('租户与计费')).not.toBeInTheDocument();
  expect(within(sidebar).getByText('财务与账单')).toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: /钱包/ })
  ).not.toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: /充值审核/ })
  ).not.toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: /账单报表/ })
  ).not.toBeInTheDocument();
  expect(
    within(sidebar).queryByRole('menuitem', { name: /用户管理/ })
  ).not.toBeInTheDocument();
  expect(within(sidebar).getByText('渠道与模型')).toBeInTheDocument();
  expect(within(sidebar).getByText('用量计费')).toBeInTheDocument();
  expect(within(sidebar).queryByText('用量分析')).not.toBeInTheDocument();
  expect(within(sidebar).getByText('系统')).toBeInTheDocument();
  expect(
    within(sidebar).getByText('工作台').closest('.ant-menu-submenu-title')
  ).toBeNull();
  const tenantsTitle = within(sidebar)
    .getByText('租户')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  expect(tenantsTitle).toHaveAttribute('aria-expanded', 'false');
  if (!tenantsTitle) {
    throw new Error('missing tenants submenu title');
  }
  fireEvent.click(tenantsTitle);
  expect(tenantsTitle).toHaveAttribute('aria-expanded', 'true');
  expect(
    within(sidebar).getByRole('menuitem', { name: /租户管理/ })
  ).toBeInTheDocument();
  fireEvent.click(tenantsTitle);
  expect(tenantsTitle).toHaveAttribute('aria-expanded', 'false');
  const financeTitle = within(sidebar)
    .getByText('财务与账单')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  expect(financeTitle).toHaveAttribute('aria-expanded', 'false');
  if (!financeTitle) {
    throw new Error('missing finance submenu title');
  }
  fireEvent.click(financeTitle);
  expect(financeTitle).toHaveAttribute('aria-expanded', 'true');
  expect(
    within(sidebar).getByRole('menuitem', { name: /钱包/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /充值审核/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /账单报表/ })
  ).toBeInTheDocument();
  fireEvent.click(financeTitle);
  expect(financeTitle).toHaveAttribute('aria-expanded', 'false');
  expect(
    within(sidebar).getByRole('menuitem', { name: /仪表盘/ })
  ).toBeInTheDocument();
  const systemTitle = within(sidebar)
    .getByText('系统')
    .closest<HTMLElement>('.ant-menu-submenu-title');
  if (!systemTitle) {
    throw new Error('missing system submenu title');
  }
  expect(systemTitle).toHaveAttribute('aria-expanded', 'false');
  fireEvent.click(systemTitle);
  expect(systemTitle).toHaveAttribute('aria-expanded', 'true');
  expect(
    within(sidebar).getByRole('menuitem', { name: /管理员账号/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /系统设置/ })
  ).toBeInTheDocument();
  fireEvent.click(systemTitle);
  expect(systemTitle).toHaveAttribute('aria-expanded', 'false');

  const breadcrumb = screen.getByLabelText('面包屑');
  expect(within(breadcrumb).getByText('首页')).toBeInTheDocument();
  expect(within(breadcrumb).getByText('仪表盘')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '通知' }));
  expect(await screen.findByText('暂无通知')).toBeInTheDocument();

  const searchInput = screen.getByLabelText('搜索页面');
  fireEvent.change(searchInput, { target: { value: '账号' } });
  expect(
    await screen.findByRole('option', { name: /管理员账号/ })
  ).toBeInTheDocument();
  fireEvent.keyDown(searchInput, { key: 'Enter', code: 'Enter' });
  await waitFor(() => {
    expect(within(breadcrumb).getByText('管理员账号')).toBeInTheDocument();
  });
  expect(within(breadcrumb).getByText('系统')).toBeInTheDocument();
  await waitFor(() => {
    expect(
      within(sidebar)
        .getByText('系统')
        .closest('.ant-menu-submenu-title')
    ).toHaveAttribute('aria-expanded', 'true');
  });
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(
    fetchMock.mock.calls.some(
      ([url]) =>
        String(url) === '/api/admin/v1/admin-users?page=1&page_size=10'
    )
  ).toBe(true);

  fireEvent.change(searchInput, { target: { value: '不存在页面' } });
  expect(await screen.findByText('未找到匹配页面')).toBeInTheDocument();
  expect(
    screen.queryByRole('option', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
}, 60000);

it('普通管理员 Dashboard 展示真实会话与空态，搜索不暴露超管入口并可从快捷入口改密', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-ops');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    if (url.startsWith('/api/admin/v1/usage/overview')) {
      return jsonResponse(emptyUsageOverview);
    }
    if (url.startsWith('/api/admin/v1/audit-logs?')) {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 6 });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(
    await screen.findByText('用量概览（近 7 天）')
  ).toBeInTheDocument();
  expect(screen.getByText('会话正常')).toBeInTheDocument();
  expect(await screen.findByText('暂无操作记录')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /管理员账号管理/ })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  expect(
    fetchMock.mock.calls.some(([url]) =>
      String(url).startsWith('/api/admin/v1/admin-users')
    )
  ).toBe(false);

  const searchInput = screen.getByLabelText('搜索页面');
  fireEvent.change(searchInput, { target: { value: '账号' } });
  expect(await screen.findByText('未找到匹配页面')).toBeInTheDocument();
  expect(
    screen.queryByRole('option', { name: /管理员账号/ })
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /修改密码/ }));
  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByLabelText('当前密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('新密码')).toBeInTheDocument();
  expect(within(dialog).getByLabelText('确认新密码')).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBe('token-ops');
}, 60000);

it('WebCrypto 信封绑定 challenge 作为 AAD 且篡改后无法解密', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (challengePurpose(url) === 'login') {
      return challengeResponse('login');
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  const envelope = await encryptCredential(
    { password: 'Secret#2026' },
    'login'
  );
  expect(envelope.challenge_id).toBe(CHALLENGE_ID);
  expect(envelope.key_id).toBe('v1');
  const pair = await rsaKeyPair;
  expect(await decryptEnvelope(envelope, pair.privateKey)).toEqual({
    password: 'Secret#2026'
  });
  await expect(
    decryptEnvelope(envelope, pair.privateKey, `${CHALLENGE_ID}x`)
  ).rejects.toThrow();
  expect(JSON.stringify(envelope)).not.toContain('Secret#2026');
});

it('WebCrypto 不可用时拒绝登录且不发送请求', async () => {
  vi.stubGlobal('crypto', {});
  const fetchMock = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', fetchMock);
  const user = userEvent.setup();

  renderApp('/login');
  await user.type(screen.getByLabelText('账号'), 'admin');
  await user.type(screen.getByLabelText('密码'), 'Secret#2026');
  await user.click(screen.getByRole('button', { name: /登\s*录/ }));

  expect(
    await screen.findByText(/当前浏览器环境不支持安全凭证加密/)
  ).toBeInTheDocument();
  expect(fetchMock).not.toHaveBeenCalled();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
});

it('管理员创建与重置密码只提交加密信封', async () => {
  const requests: { url: string; body: Record<string, unknown> }[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const purpose = challengePurpose(url);
    if (purpose) {
      return challengeResponse(purpose);
    }
    if (url === '/api/admin/v1/admin-users' && method === 'POST') {
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      requests.push({ url, body });
      return jsonResponse(aliceRecord, 201);
    }
    if (
      url === '/api/admin/v1/admin-users/alice-1/reset-password' &&
      method === 'POST'
    ) {
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      requests.push({ url, body });
      return new Response(null, { status: 204 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  const created = await createAdminUserRequest({
    username: 'alice',
    email: 'alice@example.com',
    display_name: 'Alice',
    password: 'Init#2026',
    role: 'admin'
  });
  expect(created.id).toBe('alice-1');
  await resetAdminUserPasswordRequest('alice-1', 'Reset#2026');

  expect(requests).toHaveLength(2);
  expect(requests[0].body).not.toHaveProperty('password');
  expect(requests[0].body).toMatchObject({
    username: 'alice',
    email: 'alice@example.com',
    display_name: 'Alice',
    role: 'admin'
  });
  expect(JSON.stringify(requests[0].body)).not.toContain('Init#2026');
  expect(requests[1].body).not.toHaveProperty('new_password');
  expect(JSON.stringify(requests[1].body)).not.toContain('Reset#2026');
  expect(fetchMock.mock.calls.map(([url]) => String(url))).toEqual([
    '/api/admin/v1/auth/credential-challenge?purpose=admin_create',
    '/api/admin/v1/admin-users',
    '/api/admin/v1/auth/credential-challenge?purpose=admin_reset',
    '/api/admin/v1/admin-users/alice-1/reset-password'
  ]);

  const pair = await rsaKeyPair;
  expect(
    await decryptEnvelope(
      requests[0].body.credential as CredentialEnvelope,
      pair.privateKey
    )
  ).toEqual({ password: 'Init#2026' });
  expect(
    await decryptEnvelope(
      requests[1].body.credential as CredentialEnvelope,
      pair.privateKey
    )
  ).toEqual({ new_password: 'Reset#2026' });
});
