import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor
} from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';
import type { SettingsResponse } from '../api/settings';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-012' }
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

const superAdmin = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '超级管理员',
  role: 'super_admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const regularAdmin = {
  ...superAdmin,
  id: 'admin-2',
  username: 'ops',
  email: 'ops@example.com',
  display_name: '运营管理员',
  role: 'admin'
};

const settingsResponse: SettingsResponse = {
  items: [
    {
      key: 'platform_name',
      value: '模渡',
      type: 'string',
      description: '平台显示名称',
      default_value: '模渡',
      updated_by: null,
      updated_at: null
    },
    {
      key: 'portal_registration_enabled',
      value: true,
      type: 'boolean',
      description: '门户注册开关',
      default_value: true,
      updated_by: null,
      updated_at: null
    },
    {
      key: 'portal_invite_enabled',
      value: true,
      type: 'boolean',
      description: '成员邀请开关',
      default_value: true,
      updated_by: null,
      updated_at: null
    }
  ]
};

it('审计日志页展示空态并按动作与对象类型筛选', async () => {
  const auditUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse(settingsResponse);
      }
      if (url.startsWith('/api/admin/v1/audit-logs?')) {
        auditUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/audit-logs');
  expect(
    await screen.findByRole('heading', { name: '审计日志' })
  ).toBeInTheDocument();
  expect(await screen.findByText('暂无审计记录')).toBeInTheDocument();
  expect(auditUrls[0]).toBe('/api/admin/v1/audit-logs?page=1&page_size=10');

  fireEvent.change(screen.getByLabelText('筛选动作'), {
    target: { value: 'settings.update' }
  });
  fireEvent.click(screen.getByRole('button', { name: /查\s*询/ }));
  await waitFor(() =>
    expect(auditUrls.at(-1)).toContain('action=settings.update')
  );

  fireEvent.change(screen.getByLabelText('筛选对象类型'), {
    target: { value: 'settings' }
  });
  fireEvent.click(screen.getByRole('button', { name: /查\s*询/ }));
  await waitFor(() =>
    expect(auditUrls.at(-1)).toBe(
      '/api/admin/v1/audit-logs?page=1&page_size=10&action=settings.update&target_type=settings'
    )
  );
}, 60000);

it('系统设置基础 Tab 加载默认值、超管保存参数并限制普通管理员', async () => {
  const patchBodies: unknown[] = [];
  const updatedSettings: SettingsResponse = {
    items: settingsResponse.items.map((item) => {
      if (item.key === 'platform_name') {
        return { ...item, value: '模渡运营' };
      }
      if (item.key === 'portal_invite_enabled') {
        return { ...item, value: false };
      }
      return item;
    })
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse(settingsResponse);
      }
      if (url === '/api/admin/v1/settings' && method === 'PATCH') {
        patchBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse(updatedSettings);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const first = renderAdmin('/settings');
  expect(
    await screen.findByRole('heading', { name: '系统设置' })
  ).toBeInTheDocument();
  const platformInput = await screen.findByLabelText('平台名称');
  await waitFor(() => expect(platformInput).toHaveValue('模渡'));
  expect(screen.getByRole('switch', { name: '门户开放注册' })).toBeChecked();
  const inviteSwitch = screen.getByRole('switch', { name: '门户成员邀请' });
  expect(inviteSwitch).toBeChecked();
  expect(
    screen.getByRole('switch', { name: '启用平台默认限流' })
  ).toBeChecked();
  expect(screen.getByLabelText('默认 RPM（次/分钟）')).toHaveValue('100');
  expect(screen.getByLabelText('默认 TPM（Token/分钟）')).toHaveValue(
    '1000000'
  );

  fireEvent.change(platformInput, { target: { value: '模渡运营' } });
  fireEvent.click(inviteSwitch);
  fireEvent.click(screen.getByRole('button', { name: /保\s*存/ }));
  await waitFor(() =>
    expect(patchBodies).toEqual([
      {
        values: {
          platform_name: '模渡运营',
          portal_registration_enabled: true,
          portal_invite_enabled: false,
          platform_rate_limit_enabled: true,
          platform_default_rpm_limit: 100,
          platform_default_tpm_limit: 1000000,
          recharge_account_name: '',
          recharge_bank_name: '',
          recharge_account_number: '',
          recharge_instructions: ''
        }
      }
    ])
  );
  first.unmount();

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(regularAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse(settingsResponse);
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');
  renderAdmin('/settings');
  expect(await screen.findByText('仅超级管理员可修改')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /保\s*存/ })
  ).not.toBeInTheDocument();
  expect(screen.getByLabelText('平台名称')).toBeDisabled();
  expect(screen.getByRole('switch', { name: '门户开放注册' })).toBeDisabled();
  expect(screen.getByRole('switch', { name: '门户成员邀请' })).toBeDisabled();
  expect(
    screen.getByRole('switch', { name: '启用平台默认限流' })
  ).toBeDisabled();
  expect(screen.getByLabelText('默认 RPM（次/分钟）')).toBeDisabled();
  expect(screen.getByLabelText('默认 TPM（Token/分钟）')).toBeDisabled();
}, 60000);

it('配置版本 Tab 展示最新版本、版本行与网关节点空态说明', async () => {
  const revisionUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse(settingsResponse);
      }
      if (url === '/api/admin/v1/config/revisions/latest') {
        return jsonResponse({
          revision: 42,
          table_name: 'channels',
          op: 'update',
          summary: 'channels updated',
          created_at: '2026-12-25T01:02:03Z'
        });
      }
      if (url.startsWith('/api/admin/v1/config/revisions?')) {
        revisionUrls.push(url);
        return jsonResponse({
          items: [
            {
              id: 42,
              table_name: 'channels',
              op: 'update',
              row_id: 'row-1',
              summary: 'channels updated',
              author_type: 'system',
              detail: { new_id: 'row-1' },
              created_at: '2026-12-25T01:02:03Z'
            }
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/settings');
  fireEvent.click(
    await screen.findByRole('tab', { name: '配置版本' })
  );
  expect(
    await screen.findByText('网关节点未接入（Phase 3）')
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(screen.getAllByText('channels updated').length).toBeGreaterThan(0)
  );
  expect(screen.getAllByText('42').length).toBeGreaterThan(0);
  expect(screen.getAllByText('channels').length).toBeGreaterThan(0);
  expect(revisionUrls[0]).toBe(
    '/api/admin/v1/config/revisions?page=1&page_size=10'
  );
}, 60000);

it('基础设置回填并保存充值收款信息四项', async () => {
  const patchBodies: Array<{ values: Record<string, unknown> }> = [];
  const settings = {
    items: [
      ...settingsResponse.items,
      {
        key: 'recharge_account_name',
        value: '模渡科技有限公司',
        type: 'string',
        description: '',
        default_value: '',
        updated_by: null,
        updated_at: null
      },
      {
        key: 'recharge_bank_name',
        value: '招商银行上海分行',
        type: 'string',
        description: '',
        default_value: '',
        updated_by: null,
        updated_at: null
      },
      {
        key: 'recharge_account_number',
        value: '6225880000000000',
        type: 'string',
        description: '',
        default_value: '',
        updated_by: null,
        updated_at: null
      },
      {
        key: 'recharge_instructions',
        value: '请备注租户 slug',
        type: 'string',
        description: '',
        default_value: '',
        updated_by: null,
        updated_at: null
      }
    ]
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings' && method === 'GET') {
        return jsonResponse(settings);
      }
      if (url === '/api/admin/v1/settings' && method === 'PATCH') {
        patchBodies.push(JSON.parse(String(init?.body)));
        return jsonResponse(settings);
      }
      if (url.startsWith('/api/admin/v1/recharge-orders')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/settings');
  const accountName = await screen.findByLabelText('收款户名');
  await waitFor(() => expect(accountName).toHaveValue('模渡科技有限公司'));
  expect(screen.getByLabelText('开户行')).toHaveValue('招商银行上海分行');
  expect(screen.getByLabelText('收款账号')).toHaveValue('6225880000000000');
  expect(screen.getByLabelText('充值说明')).toHaveValue('请备注租户 slug');

  fireEvent.change(accountName, { target: { value: '模渡新户名' } });
  fireEvent.change(screen.getByLabelText('开户行'), {
    target: { value: '工商银行' }
  });
  fireEvent.change(screen.getByLabelText('收款账号'), {
    target: { value: '6222000011112222' }
  });
  fireEvent.change(screen.getByLabelText('充值说明'), {
    target: { value: '转账后请上传凭证' }
  });
  fireEvent.click(screen.getByRole('button', { name: /^保\s*存$/ }));
  await waitFor(() => expect(patchBodies).toHaveLength(1));
  expect(patchBodies[0].values).toMatchObject({
    recharge_account_name: '模渡新户名',
    recharge_bank_name: '工商银行',
    recharge_account_number: '6222000011112222',
    recharge_instructions: '转账后请上传凭证'
  });
}, 60000);

it('审计日志提供可聚焦详情按钮并打开详情抽屉', async () => {
  const auditItem = {
    id: 'audit-1',
    actor_type: 'admin',
    actor_id: 'admin-1',
    actor_name: '管理员',
    action: 'settings.update',
    target_type: 'settings',
    target_id: 'platform_name',
    detail: { key: 'platform_name' },
    request_id: 'req-audit',
    ip_address: '127.0.0.1',
    created_at: '2026-12-25T01:02:03Z'
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(superAdmin);
      }
      if (url === '/api/admin/v1/settings') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/audit-logs?')) {
        return jsonResponse({
          items: [auditItem],
          total: 1,
          page: 1,
          page_size: 10
        });
      }
      if (url.startsWith('/api/admin/v1/recharge-orders')) {
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 1 });
      }
      throw new Error(`unexpected fetch ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/audit-logs');
  expect(await screen.findByText('settings.update')).toBeInTheDocument();
  const detailButton = screen.getByRole('button', { name: '详情' });
  detailButton.focus();
  expect(detailButton).toHaveFocus();
  fireEvent.click(detailButton);
  expect(
    await screen.findByText('审计详情 · settings.update')
  ).toBeInTheDocument();
  expect(document.querySelector('.usage-json')?.textContent).toContain(
    '"platform_name"'
  );
}, 60000);
