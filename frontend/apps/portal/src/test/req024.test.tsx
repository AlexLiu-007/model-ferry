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
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-024' }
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

const models = {
  items: [
    {
      id: 'm-gpt',
      name: 'gpt-4o',
      owned_by: 'openai',
      description: 'GPT-4o'
    },
    {
      id: 'm-claude',
      name: 'claude-3.5',
      owned_by: 'anthropic',
      description: 'Claude 3.5'
    }
  ]
};

const SECRET = 'sk-mf-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG';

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

const setupBackend = (initialKeys: KeySummary[]) => {
  const keys = [...initialKeys];
  const requests: { url: string; method: string; body?: unknown }[] = [];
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
          user: owner,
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
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url === '/api/portal/v1/models') {
        return jsonResponse(models);
      }
      if (url === '/api/portal/v1/keys' && method === 'POST') {
        const input = body as { name: string; allowed_models?: string[] };
        sequence += 1;
        const created = makeKey({
          id: `key-new-${sequence}`,
          name: input.name,
          key_prefix: 'sk-mf-NewKey',
          allowed_models: input.allowed_models ?? []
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
        const patch = body as { name?: string; allowed_models?: string[] };
        keys[index] = {
          ...keys[index],
          ...(patch.name !== undefined ? { name: patch.name } : {}),
          ...(patch.allowed_models !== undefined
            ? { allowed_models: patch.allowed_models }
            : {})
        };
        return jsonResponse(keys[index]);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );

  return { keys, requests };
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

it('创建 Key 时选择模型，请求体携带 allowed_models 且列表展示模型范围标签', async () => {
  const { requests } = setupBackend([]);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/keys');
  expect(
    await screen.findByRole('heading', { name: 'API Key' })
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  fireEvent.change(await screen.findByLabelText('Key 名称'), {
    target: { value: 'scoped-key' }
  });
  expect(
    screen.getAllByText('不选择任何模型时，该 Key 将无法访问任何模型').length
  ).toBeGreaterThan(0);
  await chooseOption('gpt-4o');
  await chooseOption('claude-3.5');
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  const createRequest = requests.find(
    (request) =>
      request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'scoped-key',
    allowed_models: ['gpt-4o', 'claude-3.5']
  });

  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  await waitFor(() =>
    expect(screen.queryByText('API Key 已创建')).not.toBeInTheDocument()
  );
  const row = (await screen.findByText('scoped-key')).closest('tr');
  expect(row).not.toBeNull();
  expect(within(row as HTMLElement).getByText('gpt-4o')).toBeInTheDocument();
  expect(
    within(row as HTMLElement).getByText('claude-3.5')
  ).toBeInTheDocument();
});

it('创建 Key 时不选择模型，请求体 allowed_models 为空数组且列表展示无法访问任何模型', async () => {
  const { requests } = setupBackend([]);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/keys');
  expect(
    await screen.findByRole('heading', { name: 'API Key' })
  ).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /创建 Key/ }));
  fireEvent.change(await screen.findByLabelText('Key 名称'), {
    target: { value: 'no-models' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^创\s*建$/ }));

  expect(await screen.findByText('API Key 已创建')).toBeInTheDocument();
  const createRequest = requests.find(
    (request) =>
      request.url === '/api/portal/v1/keys' && request.method === 'POST'
  );
  expect(createRequest?.body).toEqual({
    name: 'no-models',
    allowed_models: []
  });

  fireEvent.click(screen.getByRole('button', { name: /完\s*成/ }));
  await waitFor(() =>
    expect(screen.queryByText('API Key 已创建')).not.toBeInTheDocument()
  );
  const row = (await screen.findByText('no-models')).closest('tr');
  expect(row).not.toBeNull();
  expect(
    within(row as HTMLElement).getByText('无法访问任何模型')
  ).toBeInTheDocument();
});

it('编辑 Key 回显当前模型，保存提交 name 与 allowed_models 并刷新列表', async () => {
  const { requests } = setupBackend([
    makeKey({ name: 'scoped-key', allowed_models: ['gpt-4o'] })
  ]);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  renderPortal('/keys');
  const initialRow = (await screen.findByText('scoped-key')).closest('tr');
  expect(initialRow).not.toBeNull();
  expect(
    within(initialRow as HTMLElement).getByText('gpt-4o')
  ).toBeInTheDocument();

  fireEvent.click(
    within(initialRow as HTMLElement).getByRole('button', { name: /编\s*辑/ })
  );
  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByText('编辑 Key')).toBeInTheDocument();
  expect(
    within(dialog).getAllByText('不选择任何模型时，该 Key 将无法访问任何模型')
      .length
  ).toBeGreaterThan(0);
  expect(within(dialog).getByLabelText('Key 名称')).toHaveValue('scoped-key');
  await waitFor(() =>
    expect(within(dialog).getByText('gpt-4o')).toBeInTheDocument()
  );

  fireEvent.change(within(dialog).getByLabelText('Key 名称'), {
    target: { value: 'renamed-key' }
  });
  await chooseOption('gpt-4o');
  await chooseOption('claude-3.5');
  fireEvent.click(within(dialog).getByRole('button', { name: /保\s*存/ }));

  await waitFor(() =>
    expect(screen.queryByText('编辑 Key')).not.toBeInTheDocument()
  );
  const patchRequest = requests.find(
    (request) => request.method === 'PATCH'
  );
  expect(patchRequest?.body).toEqual({
    name: 'renamed-key',
    allowed_models: ['claude-3.5'],
    rpm_limit: null,
    tpm_limit: null
  });

  const updatedRow = (await screen.findByText('renamed-key')).closest('tr');
  expect(updatedRow).not.toBeNull();
  await waitFor(() =>
    expect(
      within(updatedRow as HTMLElement).getByText('claude-3.5')
    ).toBeInTheDocument()
  );
  expect(
    within(updatedRow as HTMLElement).queryByText('gpt-4o')
  ).not.toBeInTheDocument();

  fireEvent.click(
    within(updatedRow as HTMLElement).getByRole('button', { name: /编\s*辑/ })
  );
  const reopened = await screen.findByRole('dialog');
  expect(within(reopened).getByLabelText('Key 名称')).toHaveValue('renamed-key');
  await waitFor(() =>
    expect(within(reopened).getByText('claude-3.5')).toBeInTheDocument()
  );
});
