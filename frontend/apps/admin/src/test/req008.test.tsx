import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
} from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-008' }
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

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-24T01:00:00Z'
};

const tenant = {
  id: 'tenant-1',
  name: 'Acme',
  slug: 'acme',
  status: 'active',
  contact_email: null,
  contact_phone: null,
  remark: '',
  balance: 1_000_000_000,
  created_at: '2026-12-24T01:00:00Z',
  updated_at: '2026-12-24T01:00:00Z'
};

const order = {
  id: 'order-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Acme',
  amount: 1_000_000_000,
  currency: 'CNY',
  transfer_ref: 'TR-001',
  remark: '对公转账',
  status: 'pending',
  submitted_by: 'u-1',
  submitted_by_email: 'owner@acme.test',
  reviewed_by: null,
  reviewed_at: null,
  review_remark: null,
  created_at: '2026-12-24T01:00:00Z'
};

const attachment = {
  id: 'att-1',
  file_name: 'proof.png',
  content_type: 'image/png',
  size_bytes: 128
};

it('充值审核通过发送 JSON 对象，驳回备注必填', async () => {
  const user = userEvent.setup({ delay: null });
  const approveBodies: string[] = [];
  const rejectBodies: unknown[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url === '/api/admin/v1/tenants?page=1&page_size=100') {
      return jsonResponse({ items: [tenant], total: 1, page: 1, page_size: 100 });
    }
    if (url.startsWith('/api/admin/v1/recharge-orders?') && method === 'GET') {
      return jsonResponse({ items: [order], total: 1, page: 1, page_size: 20 });
    }
    if (url === '/api/admin/v1/recharge-orders/order-1' && method === 'GET') {
      return jsonResponse({ order, attachments: [attachment] });
    }
    if (url === '/api/admin/v1/recharge-orders/order-1/approve' && method === 'POST') {
      approveBodies.push(String(init?.body));
      return jsonResponse({
        order: { ...order, status: 'approved', reviewed_at: '2026-12-24T02:00:00Z' },
        wallet: { balance: 1_000_000_000, version: 1 }
      });
    }
    if (url === '/api/admin/v1/recharge-orders/order-1/reject' && method === 'POST') {
      rejectBodies.push(JSON.parse(String(init?.body)));
      return jsonResponse({
        order: {
          ...order,
          status: 'rejected',
          review_remark: '未到账',
          reviewed_at: '2026-12-24T02:00:00Z'
        }
      });
    }
    if (url.startsWith('/api/admin/v1/recharge-orders') && method === 'GET') {
      return jsonResponse({ items: [order], total: 1, page: 1, page_size: 20 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'token-admin');

  renderAdmin('/recharges');
  expect(
    await screen.findByRole('heading', { name: '充值审核' })
  ).toBeInTheDocument();
  expect(await screen.findByText('1,000.00')).toBeInTheDocument();
  expect(screen.getByText('待审核')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '查看详情' }));
  expect(await screen.findByText('proof.png')).toBeInTheDocument();
  expect(screen.getByText('对公转账')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /^通\s*过$/ }));
  expect(
    await screen.findAllByText('确认通过该充值申请？')
  ).not.toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: '确认通过' }));
  await waitFor(() => expect(approveBodies).toHaveLength(1));
  expect(JSON.parse(approveBodies[0])).toEqual({});
  await waitFor(() =>
    expect(screen.queryAllByText('确认通过该充值申请？')).toHaveLength(0)
  );

  fireEvent.click(await screen.findByRole('button', { name: '查看详情' }));
  await screen.findByText('proof.png');
  fireEvent.click(screen.getByRole('button', { name: /^驳\s*回$/ }));
  expect(await screen.findAllByText('驳回充值申请')).not.toHaveLength(0);
  fireEvent.click(screen.getByRole('button', { name: '确认驳回' }));
  expect(await screen.findByText('请填写驳回备注')).toBeInTheDocument();
  expect(rejectBodies).toHaveLength(0);

  await user.type(screen.getByLabelText('驳回备注'), '未到账');
  fireEvent.click(screen.getByRole('button', { name: '确认驳回' }));
  await waitFor(() => expect(rejectBodies).toHaveLength(1));
  expect(rejectBodies[0]).toEqual({ review_remark: '未到账' });
}, 60000);

it('调账弹窗校验金额非零与原因必填并提交负向金额', async () => {
  const user = userEvent.setup({ delay: null });
  const adjustBodies: unknown[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(adminUser);
    }
    if (url === '/api/admin/v1/tenants?page=1&page_size=100') {
      return jsonResponse({ items: [tenant], total: 1, page: 1, page_size: 100 });
    }
    if (url.startsWith('/api/admin/v1/wallets?') && method === 'GET') {
      return jsonResponse({
        items: [
          {
            id: 'wallet-1',
            tenant_id: 'tenant-1',
            tenant_name: 'Acme',
            balance: 1_000_000_000,
            frozen: 0,
            credit_limit: 0,
            currency: 'CNY',
            version: 1,
            created_at: '2026-12-24T01:00:00Z',
            updated_at: '2026-12-24T01:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    if (
      url === '/api/admin/v1/tenants/tenant-1/wallet/adjust' &&
      method === 'POST'
    ) {
      adjustBodies.push(JSON.parse(String(init?.body)));
      return jsonResponse({
        wallet: { balance: 987_660_000, version: 2 },
        ledger: {
          id: 'ledger-1',
          kind: 'adjust',
          amount: -12_340_000,
          balance_after: 987_660_000,
          idempotency_key: 'adjust-abc'
        }
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'token-admin');

  renderAdmin('/wallets');
  expect(await screen.findByText('Acme')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /^调\s*账$/ }));
  expect(await screen.findByText('钱包调账 · Acme')).toBeInTheDocument();

  const amountInput = await screen.findByLabelText('调账金额');
  const reasonInput = screen.getByLabelText('调账原因');
  fireEvent.click(screen.getByRole('button', { name: '确认调账' }));
  expect(
    await screen.findByText('请输入合法金额，最多两位小数，可带负号')
  ).toBeInTheDocument();
  expect(await screen.findByText('请填写调账原因')).toBeInTheDocument();

  await user.type(amountInput, '0');
  await user.type(reasonInput, '冲正');
  fireEvent.click(screen.getByRole('button', { name: '确认调账' }));
  expect(await screen.findByText('调账金额不能为 0')).toBeInTheDocument();
  expect(adjustBodies).toHaveLength(0);

  await user.clear(amountInput);
  await user.type(amountInput, '-12.34');
  await user.type(screen.getByLabelText('幂等键'), 'short');
  fireEvent.click(screen.getByRole('button', { name: '确认调账' }));
  expect(
    await screen.findByText('幂等键长度需为 8 到 128 个字符')
  ).toBeInTheDocument();
  expect(adjustBodies).toHaveLength(0);

  await user.clear(screen.getByLabelText('幂等键'));
  fireEvent.click(screen.getByRole('button', { name: '确认调账' }));
  await waitFor(() => expect(adjustBodies).toHaveLength(1));
  expect(adjustBodies[0]).toEqual({ amount: -12_340_000, reason: '冲正' });
  expect(
    await screen.findByText('当前余额 987.66 元')
  ).toBeInTheDocument();
}, 60000);
