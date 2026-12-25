import { configure, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'bug-023' }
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

it('portal /keys 同时挂载分配与编辑弹窗时无 duplicate-key console error', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/portal/v1/auth/me') {
        return jsonResponse({
          user: owner,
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
        return jsonResponse({
          items: [],
          total: 0,
          page: 1,
          page_size: 100
        });
      }
      if (url.startsWith('/api/portal/v1/keys?')) {
        return jsonResponse({
          items: [],
          total: 0,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_portal_token', 'owner-token');

  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
  try {
    renderPortal('/keys');
    expect(
      await screen.findByRole('heading', { name: 'API Key' })
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText('暂无 API Key')).toBeInTheDocument());

    const duplicateKeyCalls = errorSpy.mock.calls.filter((args) =>
      args.some(
        (arg) =>
          typeof arg === 'string' &&
          arg.includes('Encountered two children with the same key')
      )
    );
    expect(duplicateKeyCalls).toHaveLength(0);
  } finally {
    errorSpy.mockRestore();
  }
}, 20000);
