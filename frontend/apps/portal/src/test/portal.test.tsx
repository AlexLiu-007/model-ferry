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

it('租户注册表单校验必填与密码确认，并仅提交加密凭证信封', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  const requests: { url: string; method: string; body?: unknown }[] = [];
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    requests.push({ url, method, body });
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

  fireEvent.click(screen.getByRole('button', { name: '注册租户' }));
  expect(await screen.findByText('请输入公司名称')).toBeInTheDocument();
  expect(await screen.findByText('请输入显示名称')).toBeInTheDocument();
  expect(await screen.findByText('请输入邮箱')).toBeInTheDocument();
  expect(await screen.findByText('请输入密码')).toBeInTheDocument();

  setInput('公司名称', 'Acme');
  setInput('显示名称', 'Owner');
  setInput('邮箱', 'owner@acme.test');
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
    name: 'Acme',
    email: 'owner@acme.test',
    display_name: 'Owner'
  });
  expect(body).not.toHaveProperty('password');
  expect(JSON.stringify(body)).not.toContain('Secret#2026');
  expect(
    await decryptEnvelope(body.credential as CredentialEnvelope)
  ).toEqual({ password: 'Secret#2026' });
}, 20000);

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
}, 20000);
