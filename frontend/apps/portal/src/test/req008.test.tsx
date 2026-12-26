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
import { formatMicroCny, parseYuanToMicroCny } from '../utils/money';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-008' }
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

it('金额字符串与 micro 严格互转并拒绝非法输入', () => {
  expect(formatMicroCny(0)).toBe('0.00');
  expect(formatMicroCny(10_000)).toBe('0.01');
  expect(formatMicroCny(100_500_000)).toBe('100.50');
  expect(formatMicroCny(1_234_560_000)).toBe('1,234.56');
  expect(formatMicroCny(-300_000)).toBe('-0.30');
  expect(formatMicroCny(-1_234_560_000)).toBe('-1,234.56');

  expect(parseYuanToMicroCny('1000.00')).toBe(1_000_000_000);
  expect(parseYuanToMicroCny('0.1')).toBe(100_000);
  expect(parseYuanToMicroCny('1234.56')).toBe(1_234_560_000);
  expect(parseYuanToMicroCny('-20.5')).toBe(-20_500_000);
  expect(parseYuanToMicroCny(' 0 ')).toBe(0);
  expect(parseYuanToMicroCny('')).toBeNull();
  expect(parseYuanToMicroCny('abc')).toBeNull();
  expect(parseYuanToMicroCny('1.234')).toBeNull();
  expect(parseYuanToMicroCny('1.2.3')).toBeNull();
  expect(parseYuanToMicroCny('1e3')).toBeNull();
  expect(parseYuanToMicroCny('--1')).toBeNull();
  expect(parseYuanToMicroCny('99999999999999999999')).toBeNull();
  expect(parseYuanToMicroCny('1000000000.01')).toBeNull();
});

it('充值表单校验金额/流水号/附件限制并按分提交', async () => {
  const user = userEvent.setup();
  const postBodies: unknown[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/portal/v1/auth/me') {
      return jsonResponse({
        user: {
          id: 'u-owner',
          email: 'owner@acme.test',
          display_name: 'Owner',
          role: 'owner',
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
    if (url.startsWith('/api/portal/v1/recharge-orders?') && method === 'GET') {
      return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
    }
    if (url === '/api/portal/v1/recharge-orders' && method === 'POST') {
      postBodies.push(JSON.parse(String(init?.body)));
      return jsonResponse(
        {
          id: 'order-1',
          status: 'pending',
          amount: 100000,
          currency: 'CNY',
          transfer_ref: 'TR-001',
          created_at: '2026-12-24T01:00:00Z'
        },
        201
      );
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  const { container } = renderPortal('/recharge');
  expect(await screen.findByRole('heading', { name: '充值' })).toBeInTheDocument();

  const amountInput = await screen.findByLabelText('充值金额');
  const refInput = screen.getByLabelText('转账流水号');
  fireEvent.click(screen.getByRole('button', { name: '提交申请' }));
  expect(
    await screen.findByText('请输入大于 0 的金额，最多两位小数')
  ).toBeInTheDocument();
  expect(await screen.findByText('请输入转账流水号')).toBeInTheDocument();

  await user.type(amountInput, '12.345');
  await user.type(refInput, 'TR-001');
  fireEvent.click(screen.getByRole('button', { name: '提交申请' }));
  expect(
    await screen.findByText('请输入大于 0 的金额，最多两位小数')
  ).toBeInTheDocument();
  expect(postBodies).toHaveLength(0);

  const fileInput = container.querySelector('input[type="file"]');
  expect(fileInput).not.toBeNull();
  const oversized = new File([new Uint8Array(2 * 1024 * 1024 + 1)], 'big.png', {
    type: 'image/png'
  });
  fireEvent.change(fileInput as HTMLInputElement, {
    target: { files: [oversized] }
  });
  expect(
    await screen.findByText('单个凭证大小不能超过 2 MiB')
  ).toBeInTheDocument();

  await user.clear(amountInput);
  await user.type(amountInput, '1000.00');
  fireEvent.click(screen.getByRole('button', { name: '提交申请' }));
  await waitFor(() => expect(postBodies).toHaveLength(1));
  expect(postBodies[0]).toEqual({
    amount: 1_000_000_000,
    transfer_ref: 'TR-001',
    attachments: []
  });
}, 20000);
