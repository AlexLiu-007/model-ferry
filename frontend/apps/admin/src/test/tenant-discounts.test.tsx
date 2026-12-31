import { configure, fireEvent, render, screen, within } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { AppProviders } from '../app/providers';
import { TenantDiscountsTab } from '../features/models/TenantDiscountsTab';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown): Response =>
  new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'tenant-discounts' }
  });

const group = {
  batch_id: 'batch-1',
  tenant_id: 'tenant-1',
  tenant_name: 'Model Ferry',
  models: [
    { id: 'row-1', alias_id: 'alias-1', model_name: 'deepseek-flash' },
    { id: 'row-2', alias_id: 'alias-2', model_name: 'glm-5.3' }
  ],
  channel_id: 'channel-1',
  channel_name: 'anspire-cn',
  channel_key_id: 'key-1',
  channel_key_label: 'default',
  discount_bp: 10000,
  status: 'active',
  created_at: '2026-12-28T09:35:11Z',
  updated_at: '2026-12-28T09:35:11Z'
};

it('同批次多模型折扣聚合为一行并按批次整批删除与多选编辑', async () => {
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse({
        id: 'admin-1',
        username: 'admin',
        email: 'admin@example.com',
        display_name: '平台管理员',
        role: 'super_admin',
        status: 'active',
        created_at: '2026-12-28T09:00:00Z'
      });
    }
    if (url.startsWith('/api/admin/v1/tenant-discounts?')) {
      return jsonResponse({ items: [group], total: 1, page: 1, page_size: 20 });
    }
    if (url.startsWith('/api/admin/v1/tenants?page=1&page_size=100')) {
      return jsonResponse({
        items: [{ id: 'tenant-1', name: 'Model Ferry' }],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    if (url.startsWith('/api/admin/v1/models?page=1&page_size=100')) {
      return jsonResponse({
        items: [
          { id: 'alias-1', name: 'deepseek-flash' },
          { id: 'alias-2', name: 'glm-5.3' }
        ],
        total: 2,
        page: 1,
        page_size: 100
      });
    }
    if (url.startsWith('/api/admin/v1/channels?page=1&page_size=100')) {
      return jsonResponse({
        items: [{ id: 'channel-1', name: 'anspire-cn' }],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    if (url.startsWith('/api/admin/v1/channels/channel-1/keys?')) {
      return jsonResponse({
        items: [{ id: 'key-1', label: 'default', secret_last4: '1234' }],
        total: 1,
        page: 1,
        page_size: 100
      });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);
  window.localStorage.setItem('mf_admin_token', 'tenant-discounts-token');

  render(
    <AppProviders>
      <TenantDiscountsTab />
    </AppProviders>
  );

  expect(await screen.findByText('deepseek-flash')).toBeInTheDocument();
  expect(screen.getByText('glm-5.3')).toBeInTheDocument();
  expect(screen.getByText('共 1 条')).toBeInTheDocument();
  const tbody = document.querySelector('.ant-table-tbody') as HTMLElement;
  expect(within(tbody).getAllByRole('row')).toHaveLength(1);

  fireEvent.click(screen.getByRole('button', { name: '编辑' }));
  const dialog = await screen.findByRole('dialog');
  expect(await within(dialog).findByText('编辑租户折扣')).toBeInTheDocument();
  expect(within(dialog).getByText('deepseek-flash')).toBeInTheDocument();
  expect(within(dialog).getByText('glm-5.3')).toBeInTheDocument();
  const modelField = within(dialog).getByText('模型').closest('.ant-form-item');
  const modelHelp = modelField?.querySelector('.ant-form-item-tooltip');
  if (!modelHelp) {
    throw new Error('模型字段说明图标缺失');
  }
  fireEvent.mouseEnter(modelHelp);
  expect(
    await screen.findByText(
      '可增删模型；同一批次的模型共享租户、渠道、上游 Key、折扣与状态'
    )
  ).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole('button', { name: /取\s*消/ }));

  fireEvent.click(screen.getByRole('button', { name: '删除' }));
  expect(
    await screen.findByText('确认删除该租户折扣（含 2 个模型）？')
  ).toBeInTheDocument();
});
