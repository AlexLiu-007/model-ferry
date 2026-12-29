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
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'rate-limits' }
  });

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const existingRule = {
  id: 'rule-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  alias_id: null,
  model_name: null,
  rpm_limit: 100,
  tpm_limit: 1_000_000,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const renderAdmin = () =>
  render(
    <MemoryRouter
      initialEntries={['/tenant-rate-limits']}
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

const confirmPopover = async (title: string) => {
  const titleElement = await screen.findByText(title);
  const popover = titleElement.closest('.ant-popover');
  if (!popover) {
    throw new Error('popconfirm not found');
  }
  const buttons = within(popover as HTMLElement).getAllByRole('button');
  fireEvent.click(buttons[buttons.length - 1]);
};

it('租户限流列表支持新建租户级、模型级规则并校验至少一项限额', async () => {
  const requests: Array<{ url: string; method: string; body?: unknown }> = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const body =
        typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
      requests.push({ url, method, body });
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/tenant-rate-limits?')) {
        return jsonResponse({
          items: [existingRule],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/tenants?page=1&page_size=100')) {
        return jsonResponse({
          items: [{ id: 'tenant-1', name: 'Acme' }],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/models?page=1&page_size=100')) {
        return jsonResponse({
          items: [{ id: 'alias-1', name: 'gpt-6-2-sol' }],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/tenant-rate-limits' && method === 'POST') {
        return jsonResponse({
          ...existingRule,
          id: 'rule-2',
          ...(body as Record<string, unknown>),
          model_name: 'gpt-6-2-sol'
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin();
  expect(
    await screen.findByRole('heading', { name: '租户限流' })
  ).toBeInTheDocument();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(screen.getByText('全部模型（租户级）')).toBeInTheDocument();
  expect(screen.getByText('100')).toBeInTheDocument();
  expect(screen.getByText('1000000')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '新建租户限流' }));
  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByText('新建租户限流')).toBeInTheDocument();

  // 租户必填；RPM/TPM 至少一项。
  fireEvent.click(within(dialog).getByRole('button', { name: /创\s*建/ }));
  expect(await within(dialog).findByText('请选择租户')).toBeInTheDocument();

  await chooseOption('租户限流租户', 'Acme');
  fireEvent.click(within(dialog).getByRole('button', { name: /创\s*建/ }));
  expect(
    await within(dialog).findByText('RPM 与 TPM 至少填写一项')
  ).toBeInTheDocument();
  expect(
    requests.some((request) => request.method === 'POST')
  ).toBe(false);

  // 选择模型后提交租户+模型规则。
  await chooseOption('租户限流模型', 'gpt-6-2-sol');
  fireEvent.change(within(dialog).getByLabelText('租户限流 RPM 限额'), {
    target: { value: '50' }
  });
  fireEvent.change(within(dialog).getByLabelText('租户限流 TPM 限额'), {
    target: { value: '50000' }
  });
  fireEvent.click(within(dialog).getByRole('button', { name: /创\s*建/ }));
  await waitFor(() => {
    const create = requests.find((request) => request.method === 'POST');
    expect(create?.body).toEqual({
      tenant_id: 'tenant-1',
      alias_id: 'alias-1',
      rpm_limit: 50,
      tpm_limit: 50000
    });
  });
}, 60000);

it('编辑租户级规则并删除规则', async () => {
  const requests: Array<{ url: string; method: string; body?: unknown }> = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const body =
        typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
      requests.push({ url, method, body });
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/tenant-rate-limits?')) {
        return jsonResponse({
          items: [existingRule],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url.startsWith('/api/admin/v1/tenants?page=1&page_size=100')) {
        return jsonResponse({
          items: [{ id: 'tenant-1', name: 'Acme' }],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/admin/v1/models?page=1&page_size=100')) {
        return jsonResponse({
          items: [{ id: 'alias-1', name: 'gpt-6-2-sol' }],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      if (url === '/api/admin/v1/tenant-rate-limits/rule-1' && method === 'PATCH') {
        return jsonResponse({
          ...existingRule,
          ...(body as Record<string, unknown>)
        });
      }
      if (url === '/api/admin/v1/tenant-rate-limits/rule-1' && method === 'DELETE') {
        return new Response(null, { status: 204 });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin();
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: '编辑' }));
  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByText('编辑租户限流')).toBeInTheDocument();
  fireEvent.change(within(dialog).getByLabelText('租户限流 RPM 限额'), {
    target: { value: '120' }
  });
  fireEvent.click(within(dialog).getByRole('button', { name: /保存修改/ }));
  await waitFor(() => {
    const patch = requests.find((request) => request.method === 'PATCH');
    expect(patch?.body).toEqual({
      tenant_id: 'tenant-1',
      alias_id: null,
      rpm_limit: 120,
      tpm_limit: 1_000_000
    });
  });

  fireEvent.click(screen.getByRole('button', { name: '删除' }));
  await confirmPopover('确认删除该租户限流规则？');
  await waitFor(() => {
    expect(
      requests.some((request) => request.method === 'DELETE')
    ).toBe(true);
  });
}, 60000);
