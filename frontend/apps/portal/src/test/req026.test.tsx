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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-026' }
  });

const APPROVAL_COLUMN = 3;
const ACTIONS_COLUMN = 10;

const cellAt = (row: Element | null, index: number): HTMLElement =>
  (row as HTMLElement).querySelectorAll('td')[index] as HTMLElement;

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

const makeKey = (overrides: Partial<KeySummary> = {}): KeySummary => ({
  id: 'key-1',
  name: 'existing-key',
  key_prefix: 'sk-mf-Existing',
  status: 'active',
  approval_status: 'approved',
  reviewed_by: null,
  reviewed_at: null,
  created_by: 'u-owner',
  created_by_name: 'Owner',
  created_by_role: 'owner',
  assigned_user_id: null,
  assigned_user_name: null,
  allowed_models: [],
  rpm_limit: null,
  tpm_limit: null,
  last_used_at: null,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z',
  ...overrides
});

const setupBackend = (
  initialKeys: KeySummary[],
  currentUser: typeof owner | typeof member
) => {
  const keys = [...initialKeys];
  const requests: { url: string; method: string; body?: unknown }[] = [];

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const body =
        typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
      requests.push({ url, method, body });

      if (url === '/api/portal/v1/auth/me') {
        return jsonResponse({
          user: currentUser,
          tenant: {
            id: 'tenant-1',
            name: 'Acme',
            slug: 'acme',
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
      if (url.startsWith('/api/portal/v1/tenant/members?')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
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
      if (url === '/api/portal/v1/keys' && method === 'POST') {
        const createInput = body as { name: string; allowed_models?: string[] };
        const created = makeKey({
          id: `key-new-${keys.length + 1}`,
          name: createInput.name,
          key_prefix: 'sk-mf-NewKey',
          allowed_models: createInput.allowed_models ?? [],
          approval_status:
            currentUser.role === 'owner' ? 'approved' : 'pending',
          created_by: currentUser.id,
          created_by_name: currentUser.display_name,
          created_by_role: currentUser.role
        });
        keys.push(created);
        return jsonResponse(
          {
            ...created,
            key: 'sk-mf-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG',
            tenant_id: 'tenant-1'
          },
          201
        );
      }
      if (url.startsWith('/api/portal/v1/keys?') && method === 'GET') {
        return jsonResponse({
          items: keys,
          total: keys.length,
          page: 1,
          page_size: 20
        });
      }
      const reviewMatch = url.match(
        /^\/api\/portal\/v1\/keys\/([^/?]+)\/(approve|reject)$/
      );
      if (reviewMatch && method === 'POST') {
        const index = keys.findIndex((key) => key.id === reviewMatch[1]);
        keys[index] = {
          ...keys[index],
          approval_status:
            reviewMatch[2] === 'approve' ? 'approved' : 'rejected',
          reviewed_by: currentUser.id,
          reviewed_at: '2026-12-25T05:00:00Z'
        };
        return jsonResponse(keys[index]);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  window.localStorage.setItem(
    'mf_portal_token',
    currentUser.role === 'owner' ? 'owner-token' : 'member-token'
  );
  return requests;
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

it('member 创建 Key 后提示待审批，列表展示待审批标签且无审批操作', async () => {
  const requests = setupBackend([], member);
  renderPortal('/keys');

  expect(
    await screen.findByRole('heading', { name: 'API Key' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  fireEvent.change(await screen.findByLabelText('Key 名称'), {
    target: { value: 'member-key' }
  });
  await chooseOption('gpt-4o');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  expect(
    await screen.findByText('已提交租户管理员审批，审批通过后方可使用')
  ).toBeInTheDocument();
  expect(screen.getByLabelText('API Key')).toHaveValue(
    'sk-mf-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG'
  );
  const createRequest = requests.find(
    (request) => request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'member-key',
    allowed_models: ['gpt-4o']
  });

  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  const row = (await screen.findByText('member-key')).closest('tr');
  expect(row).not.toBeNull();
  const approvalCell = within(cellAt(row, APPROVAL_COLUMN));
  expect(approvalCell.getByText('待审批')).toBeInTheDocument();
  expect(
    approvalCell.queryByRole('button', { name: /通\s*过/ })
  ).not.toBeInTheDocument();
  expect(
    approvalCell.queryByRole('button', { name: /拒\s*绝/ })
  ).not.toBeInTheDocument();
  expect(
    within(cellAt(row, ACTIONS_COLUMN)).queryByRole('button', {
      name: /通\s*过/
    })
  ).not.toBeInTheDocument();
}, 60000);

it('owner 可通过或拒绝待审批 Key 并刷新列表', async () => {
  const requests = setupBackend(
    [
      makeKey({
        id: 'pending-a',
        name: 'pending-a',
        approval_status: 'pending',
        created_by: 'u-member',
        created_by_name: 'Member',
        created_by_role: 'member'
      }),
      makeKey({
        id: 'pending-b',
        name: 'pending-b',
        approval_status: 'pending',
        created_by: 'u-member',
        created_by_name: 'Member',
        created_by_role: 'member'
      })
    ],
    owner
  );
  renderPortal('/keys');

  const rowA = (await screen.findByText('pending-a')).closest('tr');
  const rowB = screen.getByText('pending-b').closest('tr');
  expect(rowA).not.toBeNull();
  expect(rowB).not.toBeNull();
  const approvalA = within(cellAt(rowA, APPROVAL_COLUMN));
  expect(approvalA.getByText('待审批')).toBeInTheDocument();
  expect(
    approvalA.getByRole('button', { name: /通\s*过/ })
  ).toBeInTheDocument();
  expect(
    approvalA.getByRole('button', { name: /拒\s*绝/ })
  ).toBeInTheDocument();
  const actionsA = within(cellAt(rowA, ACTIONS_COLUMN));
  for (const label of [/停\s*用/, /编\s*辑/, /分\s*配/, /删\s*除/]) {
    expect(actionsA.getByRole('button', { name: label })).toBeInTheDocument();
  }
  expect(
    actionsA.queryByRole('button', { name: /通\s*过/ })
  ).not.toBeInTheDocument();
  expect(
    actionsA.queryByRole('button', { name: /拒\s*绝/ })
  ).not.toBeInTheDocument();

  fireEvent.click(approvalA.getByRole('button', { name: /通\s*过/ }));
  await waitFor(() =>
    expect(requests).toContainEqual({
      url: '/api/portal/v1/keys/pending-a/approve',
      method: 'POST',
      body: undefined
    })
  );
  await waitFor(() =>
    expect(
      within(screen.getByText('pending-a').closest('tr') as HTMLElement).getByText(
        '已通过'
      )
    ).toBeInTheDocument()
  );
  const approvedRow = screen.getByText('pending-a').closest('tr');
  expect(
    within(cellAt(approvedRow, APPROVAL_COLUMN)).getByText('已通过')
  ).toBeInTheDocument();
  expect(
    within(cellAt(approvedRow, APPROVAL_COLUMN)).queryByRole('button', {
      name: /通\s*过/
    })
  ).not.toBeInTheDocument();
  expect(
    within(cellAt(approvedRow, APPROVAL_COLUMN)).queryByRole('button', {
      name: /拒\s*绝/
    })
  ).not.toBeInTheDocument();

  const pendingRowB = screen.getByText('pending-b').closest('tr');
  fireEvent.click(
    within(cellAt(pendingRowB, APPROVAL_COLUMN)).getByRole('button', {
      name: /拒\s*绝/
    })
  );
  const popover = (
    await screen.findByText('确认拒绝该 Key？')
  ).closest('.ant-popover');
  expect(popover).not.toBeNull();
  fireEvent.click(
    within(popover as HTMLElement).getByRole('button', { name: /拒\s*绝/ })
  );
  await waitFor(() =>
    expect(requests).toContainEqual({
      url: '/api/portal/v1/keys/pending-b/reject',
      method: 'POST',
      body: undefined
    })
  );
  await waitFor(() =>
    expect(
      within(screen.getByText('pending-b').closest('tr') as HTMLElement).getByText(
        '已拒绝'
      )
    ).toBeInTheDocument()
  );
}, 60000);

it('owner 创建的 Key 直接已通过且无审批操作与待审批提示', async () => {
  const requests = setupBackend([], owner);
  renderPortal('/keys');

  expect(
    await screen.findByRole('heading', { name: 'API Key' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  fireEvent.change(await screen.findByLabelText('Key 名称'), {
    target: { value: 'owner-key' }
  });
  await chooseOption('gpt-4o');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  expect(
    screen.queryByText('已提交租户管理员审批，审批通过后方可使用')
  ).not.toBeInTheDocument();
  const createRequest = requests.find(
    (request) => request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'owner-key',
    allowed_models: ['gpt-4o']
  });

  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  const row = (await screen.findByText('owner-key')).closest('tr');
  expect(row).not.toBeNull();
  const approvalCell = within(cellAt(row, APPROVAL_COLUMN));
  expect(approvalCell.getByText('已通过')).toBeInTheDocument();
  expect(
    approvalCell.queryByRole('button', { name: /通\s*过/ })
  ).not.toBeInTheDocument();
  expect(
    approvalCell.queryByRole('button', { name: /拒\s*绝/ })
  ).not.toBeInTheDocument();
  const actionsCell = within(cellAt(row, ACTIONS_COLUMN));
  for (const label of [/停\s*用/, /编\s*辑/, /分\s*配/, /删\s*除/]) {
    expect(actionsCell.getByRole('button', { name: label })).toBeInTheDocument();
  }
}, 60000);
