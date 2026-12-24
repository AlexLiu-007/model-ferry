import { configure, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { formatAmountYuan, type LedgerEntryRecord } from '../api/wallets';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';
import { LedgerDrawer } from '../features/wallets/LedgerDrawer';

configure({ asyncUtilTimeout: 5000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-007' }
  });

const regularAdmin = {
  id: 'ops-1',
  username: 'ops',
  email: 'ops@example.com',
  display_name: '运营管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-24T01:00:00Z'
};

const ledgerEntry: LedgerEntryRecord = {
  id: 'entry-1',
  idempotency_key: 'topup-1',
  tenant_id: 'tenant-1',
  wallet_id: 'wallet-1',
  user_id: null,
  kind: 'topup',
  amount: 10050,
  balance_after: 10050,
  ref_id: 'R-001',
  operator_type: 'admin',
  operator_id: 'ops-1',
  note: '测试入账',
  created_at: '2026-12-24T02:00:00Z'
};

it('金额最小单位格式化为元并保留两位小数', () => {
  expect(formatAmountYuan(0)).toBe('0.00');
  expect(formatAmountYuan(1)).toBe('0.01');
  expect(formatAmountYuan(100)).toBe('1.00');
  expect(formatAmountYuan(10050)).toBe('100.50');
  expect(formatAmountYuan(-30)).toBe('-0.30');
  expect(formatAmountYuan(-123456)).toBe('-1234.56');
  expect(formatAmountYuan(Number.NaN)).toBe('--');
});

it('账本抽屉只读展示流水与分页', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url.startsWith('/api/admin/v1/tenants/tenant-1/wallet/ledger?')) {
      return jsonResponse({
        items: [ledgerEntry],
        total: 1,
        page: 1,
        page_size: 10
      });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  render(
    <AppProviders queryClient={createAppQueryClient()}>
      <LedgerDrawer
        open
        tenantId="tenant-1"
        tenantName="Acme"
        onClose={() => undefined}
      />
    </AppProviders>
  );

  expect(await screen.findByText('测试入账')).toBeInTheDocument();
  expect(screen.getByText('充值入账')).toBeInTheDocument();
  expect(screen.getAllByText('100.50')).toHaveLength(2);
  expect(
    screen.getByText('账本只追加不可修改，余额仅能通过账本流水变动')
  ).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /修改余额|调整余额|充值/ })).not.toBeInTheDocument();
});

it('钱包页面为真实页面且普通管理员可访问', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-ops');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdmin);
    }
    if (url === '/api/admin/v1/tenants?page=1&page_size=100') {
      return jsonResponse({
        items: [
          {
            id: 'tenant-1',
            name: 'Acme',
            slug: 'acme',
            status: 'active',
            contact_email: null,
            contact_phone: null,
            remark: '',
            balance: 10050,
            created_at: '2026-12-24T01:00:00Z',
            updated_at: '2026-12-24T01:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    if (url.startsWith('/api/admin/v1/wallets?')) {
      return jsonResponse({
        items: [
          {
            id: 'wallet-1',
            tenant_id: 'tenant-1',
            tenant_name: 'Acme',
            balance: 10050,
            frozen: 0,
            credit_limit: 0,
            currency: 'CNY',
            version: 2,
            created_at: '2026-12-24T01:00:00Z',
            updated_at: '2026-12-24T02:00:00Z'
          }
        ],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  render(
    <MemoryRouter
      initialEntries={['/wallets']}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={createAppQueryClient()}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  );

  expect(await screen.findByText('Acme')).toBeInTheDocument();
  expect(screen.getByRole('heading', { name: '钱包' })).toBeInTheDocument();
  expect(screen.getByText('100.50')).toBeInTheDocument();
  expect(screen.queryByText('开发中')).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: /新建钱包|修改余额/ })).not.toBeInTheDocument();
  window.localStorage.clear();
});
