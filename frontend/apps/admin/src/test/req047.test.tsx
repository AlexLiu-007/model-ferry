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
import type { ChannelSummary } from '../api/channels';
import type { ModelAliasSummary } from '../api/models';
import type { ModelVersionSummary } from '../api/modelVersions';
import { AppProviders, createAppQueryClient } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 8000 });

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', 'x-request-id': 'req-047' }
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

const findModal = async () => {
  await waitFor(() => {
    if (!document.querySelector('.ant-modal-content')) {
      throw new Error('modal missing');
    }
  });
  return within(
    document.querySelector('.ant-modal-content') as HTMLElement
  );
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

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'admin@example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-25T01:00:00Z'
};

const baseAlias: ModelAliasSummary = {
  id: 'alias-1',
  name: 'gpt-4o',
  provider_id: 'provider-1',
  provider_name: 'OpenAI',
  owned_by: 'OpenAI',
  description: '通用模型',
  status: 'active',
  target_count: 1,
  is_listed: true,
  input_modalities: ['text', 'image'],
  output_modalities: ['text'],
  supports_structured_output: true,
  supports_tools: true,
  max_context_tokens: null,
  max_output_tokens: null,
  thinking_enabled: true,
  reasoning_efforts: ['low', 'max'],
  entry_protocols: ['openai_chat', 'openai_responses', 'anthropic_messages'],
  active_version_id: 'ver-1',
  active_version: 'v1',
  version_count: 3,
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const versionV1: ModelVersionSummary = {
  id: 'ver-1',
  alias_id: 'alias-1',
  version: 'v1',
  description: '初始版本',
  status: 'active',
  activated_at: '2026-12-25T01:00:00Z',
  route_count: 2,
  price_summary: { has_price: true, currency: 'USD', item_count: 2 },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const versionV2: ModelVersionSummary = {
  id: 'ver-2',
  alias_id: 'alias-1',
  version: 'v2',
  description: '灰度版本',
  status: 'inactive',
  activated_at: null,
  route_count: 0,
  price_summary: { has_price: false, currency: null, item_count: 0 },
  created_at: '2026-12-26T01:00:00Z',
  updated_at: '2026-12-26T01:00:00Z'
};

const versionV3: ModelVersionSummary = {
  id: 'ver-3',
  alias_id: 'alias-1',
  version: 'v3',
  description: '最新版本',
  status: 'inactive',
  activated_at: null,
  route_count: 0,
  price_summary: { has_price: false, currency: null, item_count: 0 },
  created_at: '2026-12-27T01:00:00Z',
  updated_at: '2026-12-27T01:00:00Z'
};

const channel: ChannelSummary = {
  id: 'channel-1',
  name: 'openai-main',
  base_url: 'https://api.openai.com',
  protocol_base_urls: {},
  weight: 1,
  status: 'active',
  remark: '',
  key_count: 1,
  auth_config: {
    auth_type: 'none',
    auth_header_name: null,
    auth_value_prefix: null,
    extra_headers: []
  },
  created_at: '2026-12-25T01:00:00Z',
  updated_at: '2026-12-25T01:00:00Z'
};

const aliasFromVersions = (
  versions: ModelVersionSummary[],
  overrides: Partial<ModelAliasSummary> = {}
): ModelAliasSummary => {
  const active = versions.find((version) => version.status === 'active');
  return {
    ...baseAlias,
    active_version_id: active?.id ?? null,
    active_version: active?.version ?? null,
    version_count: versions.length,
    is_listed: Boolean(active) && (overrides.target_count ?? baseAlias.target_count) > 0,
    ...overrides
  };
};

it('版本管理抽屉删除版本：三类 Popconfirm 文案、DELETE 请求与列表/模型刷新，0 console.error', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  let versions: ModelVersionSummary[] = [versionV1, versionV2, versionV3];
  const deleteUrls: string[] = [];
  let modelListCalls = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        modelListCalls += 1;
        return jsonResponse({
          items: [aliasFromVersions(versions)],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: versions });
      }
      if (
        url.startsWith('/api/admin/v1/models/alias-1/versions/') &&
        method === 'DELETE'
      ) {
        deleteUrls.push(url);
        const deletedId = url.split('/').pop();
        const deleted = versions.find((version) => version.id === deletedId);
        versions = versions.filter((version) => version.id !== deletedId);
        if (deleted?.status === 'active' && versions.length > 0) {
          const latest = [...versions].sort(
            (a, b) =>
              b.created_at.localeCompare(a.created_at) ||
              b.id.localeCompare(a.id)
          )[0];
          versions = versions.map((version) =>
            version.id === latest.id
              ? {
                  ...version,
                  status: 'active' as const,
                  activated_at: '2026-12-27T02:00:00Z'
                }
              : version
          );
        }
        return new Response(null, {
          status: 204,
          headers: { 'x-request-id': 'req-047' }
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const aliasRow = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!aliasRow) {
    throw new Error('alias row missing');
  }
  expect(within(aliasRow).getByText('v1')).toBeInTheDocument();
  expect(within(aliasRow).queryByText(/个版本/)).not.toBeInTheDocument();
  fireEvent.click(within(aliasRow).getByRole('button', { name: '版本管理' }));
  const drawerTitle = await screen.findByText('版本管理 · gpt-4o');
  const drawer = within(
    drawerTitle.closest('.ant-drawer') as HTMLElement
  );
  expect(await drawer.findByText('初始版本')).toBeInTheDocument();
  const callsBeforeDelete = modelListCalls;

  const v2Row = drawer.getByText('v2').closest('tr');
  if (!v2Row) {
    throw new Error('v2 row missing');
  }
  fireEvent.click(within(v2Row).getByRole('button', { name: '删除' }));
  expect(await screen.findByText('删除版本 v2？')).toBeInTheDocument();
  expect(
    screen.getByText('该版本下路由与价格将一并删除')
  ).toBeInTheDocument();
  await confirmPopover('删除版本 v2？');
  await waitFor(() =>
    expect(deleteUrls).toEqual([
      '/api/admin/v1/models/alias-1/versions/ver-2'
    ])
  );
  await waitFor(() =>
    expect(drawer.queryByText('v2')).not.toBeInTheDocument()
  );
  await waitFor(() =>
    expect(modelListCalls).toBeGreaterThan(callsBeforeDelete)
  );

  const v1Row = drawer.getByText('v1').closest('tr');
  if (!v1Row) {
    throw new Error('v1 row missing');
  }
  fireEvent.click(within(v1Row).getByRole('button', { name: '删除' }));
  expect(await screen.findByText('删除生效版本 v1？')).toBeInTheDocument();
  expect(
    screen.getByText('将自动切换到剩余最新版本')
  ).toBeInTheDocument();
  await confirmPopover('删除生效版本 v1？');
  await waitFor(() =>
    expect(deleteUrls).toEqual([
      '/api/admin/v1/models/alias-1/versions/ver-2',
      '/api/admin/v1/models/alias-1/versions/ver-1'
    ])
  );
  await waitFor(() => {
    const v3Row = drawer.getByText('v3').closest('tr');
    if (!v3Row) {
      throw new Error('v3 row missing');
    }
    expect(within(v3Row).getByText('生效')).toBeInTheDocument();
  });
  expect(
    within(screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement).getByText(
      'v3'
    )
  ).toBeInTheDocument();

  const v3Row = drawer.getByText('v3').closest('tr');
  if (!v3Row) {
    throw new Error('v3 row missing');
  }
  fireEvent.click(within(v3Row).getByRole('button', { name: '删除' }));
  expect(
    await screen.findByText('删除最后一个版本 v3？')
  ).toBeInTheDocument();
  expect(
    screen.getByText('删除后模型将变为无版本（未上架，门户不可见）')
  ).toBeInTheDocument();
  await confirmPopover('删除最后一个版本 v3？');
  await waitFor(() =>
    expect(deleteUrls).toEqual([
      '/api/admin/v1/models/alias-1/versions/ver-2',
      '/api/admin/v1/models/alias-1/versions/ver-1',
      '/api/admin/v1/models/alias-1/versions/ver-3'
    ])
  );
  expect(await drawer.findByText('暂无版本')).toBeInTheDocument();
  expect(
    await within(
      screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement
    ).findByText('未设置')
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('零版本模型列表显示未设置，价格抽屉与路由目标页提示无版本且不报错/不发价格请求', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  const priceListUrls: string[] = [];
  const routeListUrls: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [
            aliasFromVersions([], {
              is_listed: false,
              target_count: 0,
              active_version_id: null,
              active_version: null,
              version_count: 0
            })
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: [] });
      }
      if (url.startsWith('/api/admin/v1/models/prices?')) {
        priceListUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 100 });
      }
      if (url.startsWith('/api/admin/v1/route-targets?')) {
        routeListUrls.push(url);
        return jsonResponse({ items: [], total: 0, page: 1, page_size: 20 });
      }
      if (url.startsWith('/api/admin/v1/channels?')) {
        return jsonResponse({
          items: [channel],
          total: 1,
          page: 1,
          page_size: 100
        });
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  const modelsView = renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const row = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  expect(within(row).getByText('未设置')).toBeInTheDocument();
  expect(within(row).queryByText(/个版本/)).not.toBeInTheDocument();
  expect(within(row).getByText('未上架')).toBeInTheDocument();
  fireEvent.click(within(row).getByRole('button', { name: '价格配置' }));
  const drawer = within(await screen.findByRole('dialog'));
  expect(await drawer.findByText('价格配置 · gpt-4o')).toBeInTheDocument();
  expect(
    await drawer.findByText('该模型暂无版本，请先在版本管理中创建版本')
  ).toBeInTheDocument();
  expect(drawer.queryByText('暂无模型价格')).not.toBeInTheDocument();
  expect(priceListUrls).toHaveLength(0);
  modelsView.unmount();

  renderAdmin('/route-targets?alias_id=alias-1');
  expect(
    await screen.findByRole('heading', { name: '模型路由' })
  ).toBeInTheDocument();
  expect(
    await screen.findByText('该模型暂无版本，请先在版本管理中创建版本')
  ).toBeInTheDocument();
  const newTargetButton = screen.getByRole('button', {
    name: '新建模型路由'
  });
  await waitFor(() => expect(newTargetButton).toBeDisabled());
  await waitFor(() => expect(routeListUrls.length).toBeGreaterThan(0));
  expect(priceListUrls).toHaveLength(0);
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('零版本版本管理抽屉显示空态并可新建首个版本，首个版本自动生效并刷新列表', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  let versions: ModelVersionSummary[] = [];
  const createBodies: unknown[] = [];
  let modelListCalls = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        modelListCalls += 1;
        return jsonResponse({
          items: [
            aliasFromVersions(versions, {
              is_listed: false,
              target_count: 0,
              ...(versions.length === 0
                ? {
                    active_version_id: null,
                    active_version: null,
                    version_count: 0
                  }
                : {})
            })
          ],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: versions });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as {
          version: string;
          description?: string;
          copy_from_version_id?: string | null;
        };
        createBodies.push(body);
        const created: ModelVersionSummary = {
          id: 'ver-first',
          alias_id: 'alias-1',
          version: body.version,
          description: body.description ?? '',
          status: 'active',
          activated_at: '2026-12-27T01:00:00Z',
          route_count: 0,
          price_summary: { has_price: false, currency: null, item_count: 0 },
          created_at: '2026-12-27T01:00:00Z',
          updated_at: '2026-12-27T01:00:00Z'
        };
        versions = [created];
        return jsonResponse(created, 201);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const row = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!row) {
    throw new Error('alias row missing');
  }
  expect(within(row).getByText('未设置')).toBeInTheDocument();
  expect(within(row).queryByText(/个版本/)).not.toBeInTheDocument();
  fireEvent.click(within(row).getByRole('button', { name: '版本管理' }));
  const drawerTitle = await screen.findByText('版本管理 · gpt-4o');
  const drawer = within(
    drawerTitle.closest('.ant-drawer') as HTMLElement
  );
  expect(await drawer.findByText('暂无版本')).toBeInTheDocument();
  const callsBeforeCreate = modelListCalls;

  fireEvent.click(drawer.getByRole('button', { name: '新建版本' }));
  const modal = await findModal();
  expect(
    modal.getByRole('checkbox', { name: '复制当前生效版本路由与价格' })
  ).toBeDisabled();
  fireEvent.change(modal.getByLabelText('版本号'), {
    target: { value: 'v1' }
  });
  fireEvent.change(modal.getByLabelText('版本描述'), {
    target: { value: '首个版本' }
  });
  fireEvent.click(modal.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    version: 'v1',
    description: '首个版本',
    copy_from_version_id: null
  });
  await waitFor(() =>
    expect(document.querySelector('.ant-modal-content')).toBeNull()
  );
  expect(await drawer.findByText('v1')).toBeInTheDocument();
  const createdRow = drawer.getByText('v1').closest('tr');
  if (!createdRow) {
    throw new Error('created version row missing');
  }
  expect(within(createdRow).getByText('生效')).toBeInTheDocument();
  expect(
    await within(
      screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement
    ).findByText('v1')
  ).toBeInTheDocument();
  await waitFor(() =>
    expect(modelListCalls).toBeGreaterThan(callsBeforeCreate)
  );
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);

it('删除最后一个版本后不关闭抽屉直接新建版本，不携带已删除 copy_from_version_id 且首版本自动生效', async () => {
  const errorSpy = vi
    .spyOn(console, 'error')
    .mockImplementation(() => undefined);
  let versions: ModelVersionSummary[] = [versionV1];
  const deleteUrls: string[] = [];
  const createBodies: unknown[] = [];
  let staleCopyAttempts = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      if (url === '/api/admin/v1/auth/me') {
        return jsonResponse(adminUser);
      }
      if (url.startsWith('/api/admin/v1/models?')) {
        return jsonResponse({
          items: [aliasFromVersions(versions)],
          total: 1,
          page: 1,
          page_size: 20
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'GET') {
        return jsonResponse({ items: versions });
      }
      if (
        url === '/api/admin/v1/models/alias-1/versions/ver-1' &&
        method === 'DELETE'
      ) {
        deleteUrls.push(url);
        versions = [];
        return new Response(null, {
          status: 204,
          headers: { 'x-request-id': 'req-047' }
        });
      }
      if (url === '/api/admin/v1/models/alias-1/versions' && method === 'POST') {
        const body = JSON.parse(String(init?.body)) as {
          version: string;
          description?: string;
          copy_from_version_id?: string | null;
        };
        if (body.copy_from_version_id === 'ver-1') {
          staleCopyAttempts += 1;
          return jsonResponse(
            {
              error: {
                code: 'not_found',
                message: 'resource not found',
                request_id: 'req-047'
              }
            },
            404
          );
        }
        createBodies.push(body);
        const created: ModelVersionSummary = {
          id: 'ver-recreated',
          alias_id: 'alias-1',
          version: body.version,
          description: body.description ?? '',
          status: 'active',
          activated_at: '2026-12-27T03:00:00Z',
          route_count: 0,
          price_summary: { has_price: false, currency: null, item_count: 0 },
          created_at: '2026-12-27T03:00:00Z',
          updated_at: '2026-12-27T03:00:00Z'
        };
        versions = [created];
        return jsonResponse(created, 201);
      }
      throw new Error(`unexpected fetch ${method} ${url}`);
    })
  );
  window.localStorage.setItem('mf_admin_token', 'admin-token');

  renderAdmin('/models');
  expect(await screen.findByText('gpt-4o')).toBeInTheDocument();
  const aliasRow = screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement | null;
  if (!aliasRow) {
    throw new Error('alias row missing');
  }
  expect(within(aliasRow).getByText('v1')).toBeInTheDocument();
  fireEvent.click(within(aliasRow).getByRole('button', { name: '版本管理' }));
  const drawerTitle = await screen.findByText('版本管理 · gpt-4o');
  const drawer = within(
    drawerTitle.closest('.ant-drawer') as HTMLElement
  );
  expect(await drawer.findByText('初始版本')).toBeInTheDocument();

  const v1Row = drawer.getByText('v1').closest('tr');
  if (!v1Row) {
    throw new Error('v1 row missing');
  }
  fireEvent.click(within(v1Row).getByRole('button', { name: '删除' }));
  expect(
    await screen.findByText('删除最后一个版本 v1？')
  ).toBeInTheDocument();
  await confirmPopover('删除最后一个版本 v1？');
  await waitFor(() =>
    expect(deleteUrls).toEqual([
      '/api/admin/v1/models/alias-1/versions/ver-1'
    ])
  );
  expect(await drawer.findByText('暂无版本')).toBeInTheDocument();
  expect(
    await within(
      screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement
    ).findByText('未设置')
  ).toBeInTheDocument();

  fireEvent.click(drawer.getByRole('button', { name: '新建版本' }));
  const modal = await findModal();
  const copyCheckbox = modal.getByRole('checkbox', {
    name: '复制当前生效版本路由与价格'
  });
  expect(copyCheckbox).toBeDisabled();
  expect(copyCheckbox).not.toBeChecked();
  fireEvent.change(modal.getByLabelText('版本号'), {
    target: { value: 'v1' }
  });
  fireEvent.change(modal.getByLabelText('版本描述'), {
    target: { value: '删除后立即新建' }
  });
  fireEvent.click(modal.getByRole('button', { name: /^创\s*建$/ }));
  await waitFor(() => expect(createBodies).toHaveLength(1));
  expect(createBodies[0]).toEqual({
    version: 'v1',
    description: '删除后立即新建',
    copy_from_version_id: null
  });
  expect(staleCopyAttempts).toBe(0);
  await waitFor(() =>
    expect(document.querySelector('.ant-modal-content')).toBeNull()
  );
  expect(await drawer.findByText('v1')).toBeInTheDocument();
  const recreatedRow = drawer.getByText('v1').closest('tr');
  if (!recreatedRow) {
    throw new Error('recreated version row missing');
  }
  expect(within(recreatedRow).getByText('生效')).toBeInTheDocument();
  expect(
    await within(
      screen.getByText('gpt-4o').closest('.model-alias-card') as HTMLElement
    ).findByText('v1')
  ).toBeInTheDocument();
  expect(errorSpy).not.toHaveBeenCalled();
  errorSpy.mockRestore();
}, 60000);
