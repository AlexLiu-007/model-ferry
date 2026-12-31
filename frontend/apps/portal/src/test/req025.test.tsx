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

const SECRET = 'sk-mf-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG';

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-025' }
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

const setupBackend = (initialKeys: KeySummary[], initialUser = owner) => {
  const keys = [...initialKeys];
  const requests: { url: string; method: string; body?: unknown }[] = [];
  let currentUser: typeof owner | typeof member = initialUser;
  let sequence = 0;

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
      if (url === '/api/portal/v1/keys' && method === 'POST') {
        const createInput = body as {
          name: string;
          assigned_user_id?: string;
          allowed_models?: string[];
          rpm_limit?: number;
          tpm_limit?: number;
        };
        sequence += 1;
        const created = makeKey({
          id: `key-new-${sequence}`,
          name: createInput.name,
          key_prefix: 'sk-mf-NewKey',
          assigned_user_id: createInput.assigned_user_id ?? null,
          assigned_user_name: createInput.assigned_user_id ? 'Member' : null,
          allowed_models: createInput.allowed_models ?? [],
          rpm_limit: createInput.rpm_limit ?? null,
          tpm_limit: createInput.tpm_limit ?? null
        });
        keys.push(created);
        return jsonResponse(
          {
            ...created,
            key: SECRET,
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
      const patchMatch = url.match(/^\/api\/portal\/v1\/keys\/([^/?]+)$/);
      if (patchMatch && method === 'PATCH') {
        const index = keys.findIndex((key) => key.id === patchMatch[1]);
        const patch = body as {
          name?: string;
          allowed_models?: string[];
          assigned_user_id?: string | null;
          rpm_limit?: number | null;
          tpm_limit?: number | null;
        };
        keys[index] = {
          ...keys[index],
          ...(patch.name !== undefined ? { name: patch.name } : {}),
          ...(patch.allowed_models !== undefined
            ? { allowed_models: patch.allowed_models }
            : {}),
          ...(patch.assigned_user_id !== undefined
            ? {
                assigned_user_id: patch.assigned_user_id,
                assigned_user_name: patch.assigned_user_id ? 'Member' : null
              }
            : {}),
          ...(patch.rpm_limit !== undefined
            ? { rpm_limit: patch.rpm_limit }
            : {}),
          ...(patch.tpm_limit !== undefined
            ? { tpm_limit: patch.tpm_limit }
            : {})
        };
        return jsonResponse(keys[index]);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  return {
    requests,
    setUser: (next: typeof owner | typeof member) => {
      currentUser = next;
    }
  };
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

it('owner 编辑弹窗校验并提交 rpm_limit/tpm_limit，重开回显，清空提交 null', async () => {
  const { requests } = setupBackend([
    makeKey({ id: 'key-limit', name: 'team-key' })
  ]);
  window.localStorage.setItem('mf_portal_token', 'owner-token');
  renderPortal('/keys');

  const row = (await screen.findByText('team-key')).closest('tr');
  expect(row).not.toBeNull();
  fireEvent.click(
    within(row as HTMLElement).getByRole('button', { name: /编\s*辑/ })
  );
  const dialog = await screen.findByRole('dialog');
  const rpmInput = within(dialog).getByLabelText('RPM 限额（次/分钟，可选）');
  const tpmInput = within(dialog).getByLabelText('TPM 限额（Token/分钟，可选）');
  const saveButton = within(dialog).getByRole('button', { name: /保\s*存/ });
  expect(rpmInput).toHaveValue('');
  expect(tpmInput).toHaveValue('');

  const patches = () =>
    requests.filter((request) => request.method === 'PATCH');
  const expectInvalid = async (rpm: string, tpm: string, message: RegExp) => {
    fireEvent.change(rpmInput, { target: { value: rpm } });
    fireEvent.change(tpmInput, { target: { value: tpm } });
    fireEvent.click(saveButton);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(patches()).toHaveLength(0);
  };
  await expectInvalid('0', '', /RPM 限额必须为/);
  await expectInvalid('-1', '', /RPM 限额必须为/);
  await expectInvalid('1.5', '', /RPM 限额必须为/);
  await expectInvalid('1000001', '', /RPM 限额必须为/);
  await expectInvalid('', '1000000001', /TPM 限额必须为/);

  fireEvent.change(rpmInput, { target: { value: '100' } });
  fireEvent.change(tpmInput, { target: { value: '50000' } });
  fireEvent.click(saveButton);
  await waitFor(() => expect(patches()).toHaveLength(1));
  expect(patches()[0].body).toEqual({
    name: 'team-key',
    allowed_models: [],
    rpm_limit: 100,
    tpm_limit: 50000
  });
  await waitFor(() =>
    expect(screen.queryByText('编辑 Key')).not.toBeInTheDocument()
  );

  const updatedRow = (await screen.findByText('team-key')).closest('tr');
  await waitFor(() =>
    expect(
      within(updatedRow as HTMLElement).getByText('RPM 100 · TPM 50000')
    ).toBeInTheDocument()
  );
  fireEvent.click(
    within(updatedRow as HTMLElement).getByRole('button', { name: /编\s*辑/ })
  );
  const reopened = await screen.findByRole('dialog');
  expect(
    within(reopened).getByLabelText('RPM 限额（次/分钟，可选）')
  ).toHaveValue('100');
  expect(
    within(reopened).getByLabelText('TPM 限额（Token/分钟，可选）')
  ).toHaveValue('50000');

  fireEvent.change(
    within(reopened).getByLabelText('RPM 限额（次/分钟，可选）'),
    { target: { value: '200' } }
  );
  fireEvent.change(
    within(reopened).getByLabelText('TPM 限额（Token/分钟，可选）'),
    { target: { value: '' } }
  );
  fireEvent.click(within(reopened).getByRole('button', { name: /保\s*存/ }));
  await waitFor(() => expect(patches()).toHaveLength(2));
  expect(patches()[1].body).toEqual({
    name: 'team-key',
    allowed_models: [],
    rpm_limit: 200,
    tpm_limit: null
  });
  await waitFor(() =>
    expect(screen.queryByText('编辑 Key')).not.toBeInTheDocument()
  );
  const clearedRow = (await screen.findByText('team-key')).closest('tr');
  await waitFor(() =>
    expect(
      within(clearedRow as HTMLElement).getByText('RPM 200 · TPM 不限')
    ).toBeInTheDocument()
  );
}, 60000);

it('列表展示不限额与 RPM/TPM，owner 创建携带限额，member 创建/编辑无这两个字段', async () => {
  const { requests, setUser } = setupBackend([
    makeKey({ id: 'k-none', name: 'none-key' }),
    makeKey({
      id: 'k-both',
      name: 'both-key',
      rpm_limit: 100,
      tpm_limit: 50000
    }),
    makeKey({
      id: 'k-member',
      name: 'member-key',
      created_by: 'u-member',
      created_by_name: 'Member',
      created_by_role: 'member',
      rpm_limit: 20,
      tpm_limit: null
    })
  ]);
  window.localStorage.setItem('mf_portal_token', 'owner-token');
  const view = renderPortal('/keys');

  const noneRow = (await screen.findByText('none-key')).closest('tr');
  expect(
    within(noneRow as HTMLElement).getByText('不限额')
  ).toBeInTheDocument();
  const bothRow = screen.getByText('both-key').closest('tr');
  expect(
    within(bothRow as HTMLElement).getByText('RPM 100 · TPM 50000')
  ).toBeInTheDocument();
  const memberRow = screen.getByText('member-key').closest('tr');
  expect(
    within(memberRow as HTMLElement).getByText('RPM 20 · TPM 不限')
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  const ownerDialog = await screen.findByRole('dialog');
  fireEvent.change(within(ownerDialog).getByLabelText('Key 名称'), {
    target: { value: 'rate-key' }
  });
  await chooseOption('gpt-4o');
  fireEvent.change(
    within(ownerDialog).getByLabelText('RPM 限额（次/分钟，可选）'),
    { target: { value: '100' } }
  );
  fireEvent.change(
    within(ownerDialog).getByLabelText('TPM 限额（Token/分钟，可选）'),
    { target: { value: '50000' } }
  );
  fireEvent.click(
    within(ownerDialog).getByRole('button', { name: /^创\s*建$/ })
  );
  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  const createRequest = requests.find(
    (request) =>
      request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'rate-key',
    allowed_models: ['gpt-4o'],
    rpm_limit: 100,
    tpm_limit: 50000
  });
  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  await waitFor(() =>
    expect(screen.queryByText('API Key 已创建')).not.toBeInTheDocument()
  );
  view.unmount();

  setUser(member);
  window.localStorage.setItem('mf_portal_token', 'member-token');
  renderPortal('/keys');
  expect(
    await screen.findByRole('heading', { name: 'API Key' })
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  const memberCreateDialog = await screen.findByRole('dialog');
  expect(
    within(memberCreateDialog).queryByLabelText('RPM 限额（次/分钟，可选）')
  ).not.toBeInTheDocument();
  expect(
    within(memberCreateDialog).queryByLabelText('TPM 限额（Token/分钟，可选）')
  ).not.toBeInTheDocument();
  expect(
    within(memberCreateDialog).queryByText('RPM 限额（次/分钟，可选）')
  ).not.toBeInTheDocument();
  fireEvent.click(
    within(memberCreateDialog).getByRole('button', { name: /取\s*消/ })
  );
  await waitFor(() =>
    expect(screen.queryByText('创建 API Key')).not.toBeInTheDocument()
  );

  const ownRow = (await screen.findByText('member-key')).closest('tr');
  fireEvent.click(
    within(ownRow as HTMLElement).getByRole('button', { name: /编\s*辑/ })
  );
  const memberEditDialog = await screen.findByRole('dialog');
  expect(
    within(memberEditDialog).queryByLabelText('RPM 限额（次/分钟，可选）')
  ).not.toBeInTheDocument();
  expect(
    within(memberEditDialog).queryByLabelText('TPM 限额（Token/分钟，可选）')
  ).not.toBeInTheDocument();
  fireEvent.change(within(memberEditDialog).getByLabelText('Key 名称'), {
    target: { value: 'member-renamed' }
  });
  fireEvent.click(
    within(memberEditDialog).getByRole('button', { name: /保\s*存/ })
  );
  await waitFor(() =>
    expect(
      requests.filter((request) => request.method === 'PATCH')
    ).toHaveLength(1)
  );
  expect(
    requests.find((request) => request.method === 'PATCH')?.body
  ).toEqual({
    name: 'member-renamed',
    allowed_models: []
  });
}, 60000);
