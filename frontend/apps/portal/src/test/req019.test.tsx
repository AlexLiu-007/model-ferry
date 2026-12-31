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
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-019' }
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

const owner = {
  id: 'u-owner',
  email: 'owner@acme.test',
  display_name: 'Owner',
  role: 'owner',
  tenant_id: 'tenant-1'
};

const member = {
  id: 'u-member',
  email: 'member@acme.test',
  display_name: 'Member',
  role: 'member',
  tenant_id: 'tenant-1'
};

const memberList = {
  items: [
    {
      id: 'u-owner',
      email: 'owner@acme.test',
      display_name: 'Owner',
      role: 'owner',
      status: 'active',
      disabled_reason: null,
      registered_at: '2026-12-24T01:00:00Z',
      last_login_at: null
    },
    {
      id: 'u-member',
      email: 'member@acme.test',
      display_name: 'Member',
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
};

const ownerKey: KeySummary = {
  id: 'key-owner',
  name: 'owner-key',
  key_prefix: 'sk-mf-Owner1',
  status: 'active',
  approval_status: 'approved',
  reviewed_by: null,
  reviewed_at: null,
  created_by: 'u-owner',
  created_by_name: 'Owner',
  created_by_role: 'owner',
  assigned_user_id: 'u-member',
  assigned_user_name: 'Member',
  allowed_models: [],
  rpm_limit: null,
  tpm_limit: null,
  last_used_at: null,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const memberKey: KeySummary = {
  id: 'key-member',
  name: 'member-key',
  key_prefix: 'sk-mf-Member1',
  status: 'disabled',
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
  created_at: '2026-12-25T02:00:00Z',
  updated_at: '2026-12-25T02:00:00Z'
};

const SECRET = 'sk-mf-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG';

const mockMe = (user: typeof owner | typeof member): Response =>
  jsonResponse({
    user,
    tenant: { id: 'tenant-1', name: 'Acme', slug: 'acme', status: 'active' }
  });

const baseHandler = (
  url: string,
  user: typeof owner | typeof member
): Response | null => {
  if (url === '/api/portal/v1/auth/me') {
    return mockMe(user);
  }
  if (url === '/api/portal/v1/wallet') {
    return jsonResponse({
      balance: 0,
      currency: 'CNY',
      updated_at: '2026-12-25T06:00:00Z'
    });
  }
  if (url.startsWith('/api/portal/v1/tenant/members?')) {
    return jsonResponse(memberList);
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
  return null;
};

const chooseOption = async (optionTitle: string) => {
  fireEvent.mouseDown(screen.getByRole('combobox', { name: '可访问模型' }));
  const options = await screen.findAllByTitle(optionTitle);
  const option =
    options.find((element) =>
      element.classList.contains('ant-select-item-option')
    ) ?? options[0];
  fireEvent.click(option);
};

it('创建成功后在同一弹窗展示一次性密钥并可复制，关闭后列表仅显示前缀', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText }
  });

  const requests: { url: string; method: string; body?: unknown }[] = [];
  let created = false;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const body =
        typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
      requests.push({ url, method, body });
      if (url === '/api/portal/v1/keys' && method === 'POST') {
        created = true;
        return jsonResponse(
          {
            id: 'key-new',
            name: 'prod',
            key: SECRET,
            key_prefix: SECRET.slice(0, 12),
            status: 'active',
            approval_status: 'approved',
            reviewed_by: null,
            reviewed_at: null,
            tenant_id: 'tenant-1',
            created_by: 'u-owner',
            assigned_user_id: null,
            allowed_models: [],
            rpm_limit: null,
            tpm_limit: null,
            created_at: '2026-12-25T03:00:00Z'
          },
          201
        );
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        return jsonResponse({
          items: created
            ? [
                {
                  ...ownerKey,
                  id: 'key-new',
                  name: 'prod',
                  key_prefix: SECRET.slice(0, 12),
                  assigned_user_id: null,
                  assigned_user_name: null
                }
              ]
            : [],
          total: created ? 1 : 0,
          page: 1,
          page_size: 20
        });
      }
      const response = baseHandler(url, owner);
      if (!response) {
        throw new Error(`unexpected fetch ${method} ${url}`);
      }
      return response;
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/keys');
  expect(await screen.findByRole('heading', { name: 'API Key' })).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  fireEvent.change(await screen.findByLabelText('Key 名称'), {
    target: { value: 'prod' }
  });
  await chooseOption('gpt-4o');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  expect(
    screen.getByText('请妥善保存；后续可在列表复制完整 Key，请勿泄露')
  ).toBeInTheDocument();
  const createdDialog = await screen.findByRole('dialog');
  expect(within(createdDialog).getByLabelText('API Key')).toHaveValue(SECRET);

  fireEvent.click(
    within(createdDialog).getByRole('button', { name: /复\s*制/ })
  );
  await waitFor(() => expect(writeText).toHaveBeenCalledWith(SECRET));

  const createRequest = requests.find(
    (request) => request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'prod',
    allowed_models: ['gpt-4o']
  });

  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  await waitFor(() =>
    expect(screen.queryByText('API Key 已创建')).not.toBeInTheDocument()
  );
  expect(await screen.findByText(SECRET.slice(0, 12))).toBeInTheDocument();
  expect(document.body.textContent).not.toContain(SECRET);
  for (let index = 0; index < window.localStorage.length; index += 1) {
    const key = window.localStorage.key(index) ?? '';
    expect(window.localStorage.getItem(key)).not.toContain(SECRET);
  }
}, 60000);

it('owner 拥有全部操作，member 仅自己创建的 Key 可操作且创建弹窗无分配下拉', async () => {
  let currentUser = owner;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url.startsWith('/api/portal/v1/keys?')) {
        return jsonResponse({
          items: [ownerKey, memberKey],
          total: 2,
          page: 1,
          page_size: 20
        });
      }
      const response = baseHandler(url, currentUser);
      if (!response) {
        throw new Error(`unexpected fetch ${method} ${url}`);
      }
      return response;
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  const first = renderPortal('/keys');
  expect(await screen.findByText('owner-key')).toBeInTheDocument();

  const ownerRow = screen.getByText('owner-key').closest('tr');
  const memberRow = screen.getByText('member-key').closest('tr');
  expect(ownerRow).not.toBeNull();
  expect(memberRow).not.toBeNull();
  const ownerActions = within(ownerRow as HTMLElement);
  expect(
    ownerActions.getByRole('button', { name: /停\s*用/ })
  ).toBeInTheDocument();
  const memberActions = within(memberRow as HTMLElement);
  expect(
    memberActions.getByRole('button', { name: /启\s*用/ })
  ).toBeInTheDocument();
  for (const actions of [ownerActions, memberActions]) {
    expect(
      actions.getByRole('button', { name: /编\s*辑/ })
    ).toBeInTheDocument();
    expect(
      actions.getByRole('button', { name: /分\s*配/ })
    ).toBeInTheDocument();
    expect(
      actions.getByRole('button', { name: /删\s*除/ })
    ).toBeInTheDocument();
  }
  expect(
    ownerActions.getByRole('button', { name: /分\s*配/ })
  ).toBeEnabled();
  const memberAssignButton = memberActions.getByRole('button', {
    name: /分\s*配/
  });
  expect(memberAssignButton).toBeDisabled();
  const tooltipTrigger = memberAssignButton.parentElement;
  if (!tooltipTrigger) {
    throw new Error('assign tooltip trigger missing');
  }
  fireEvent.mouseEnter(tooltipTrigger);
  expect(
    await screen.findByText('成员创建的 Key 不支持分配')
  ).toBeInTheDocument();
  expect(
    within(ownerRow as HTMLElement).getByText('Member')
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  expect(await screen.findByText('分配给成员（可选）')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /取\s*消/ }));
  await waitFor(() =>
    expect(screen.queryByText('分配给成员（可选）')).not.toBeInTheDocument()
  );
  first.unmount();

  currentUser = member;
  window.localStorage.setItem('mf_portal_token', 'member-token');
  renderPortal('/keys');
  expect(await screen.findByText('owner-key')).toBeInTheDocument();

  const readOnlyRow = screen.getByText('owner-key').closest('tr');
  const ownRow = screen.getByText('member-key').closest('tr');
  const readOnlyActions = within(readOnlyRow as HTMLElement);
  expect(
    readOnlyActions.getByRole('button', { name: /停\s*用/ })
  ).toBeDisabled();
  expect(
    readOnlyActions.getByRole('button', { name: /编\s*辑/ })
  ).toBeDisabled();
  expect(
    readOnlyActions.getByRole('button', { name: /删\s*除/ })
  ).toBeDisabled();
  expect(
    readOnlyActions.queryByRole('button', { name: /分\s*配/ })
  ).not.toBeInTheDocument();
  const readOnlyActionGroup = readOnlyRow?.querySelector('.keys-table__actions');
  if (!readOnlyActionGroup) {
    throw new Error('read-only action group missing');
  }
  fireEvent.mouseEnter(readOnlyActionGroup);
  expect(
    await screen.findByText('管理员分配的 Key 仅可查看，不能停用、编辑或删除')
  ).toBeInTheDocument();

  const ownActions = within(ownRow as HTMLElement);
  expect(
    ownActions.getByRole('button', { name: /启\s*用/ })
  ).toBeEnabled();
  expect(
    ownActions.getByRole('button', { name: /编\s*辑/ })
  ).toBeEnabled();
  expect(
    ownActions.getByRole('button', { name: /删\s*除/ })
  ).toBeEnabled();
  expect(
    ownActions.queryByRole('button', { name: /分\s*配/ })
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  expect(await screen.findByText('创建 API Key')).toBeInTheDocument();
  expect(screen.queryByText('分配给成员（可选）')).not.toBeInTheDocument();
}, 60000);
