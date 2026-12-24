import {
  configure,
  fireEvent,
  render,
  screen,
  waitFor,
  within
} from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import dayjs from 'dayjs';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import type { ChangePasswordInput } from '../api/auth';
import type { AdminUserRecord } from '../api/admin-users';
import { createAppQueryClient, AppProviders } from '../app/providers';
import { AppRoutes } from '../app/router';

configure({ asyncUtilTimeout: 5000 });

const adminUser = {
  id: 'admin-1',
  username: 'admin',
  email: 'Admin@Example.com',
  display_name: '平台管理员',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-24T01:00:00Z'
};

const jsonResponse = (
  body: unknown,
  status = 200,
  requestId = 'req-test'
): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json',
      'x-request-id': requestId
    }
  });

const renderApp = (
  initialEntry: string,
  queryClient = createAppQueryClient()
) => ({
  queryClient,
  ...render(
    <MemoryRouter
      initialEntries={[initialEntry]}
      future={{ v7_relativeSplatPath: true, v7_startTransition: true }}
    >
      <AppProviders queryClient={queryClient}>
        <AppRoutes />
      </AppProviders>
    </MemoryRouter>
  )
});

it('登录失败提示后端错误，随后成功写入 token 并进入仪表盘', async () => {
  const user = userEvent.setup();
  const fetchMock = vi
    .fn<typeof fetch>()
    .mockResolvedValueOnce(
      jsonResponse(
        {
          error: {
            code: 'invalid_credentials',
            message: '用户名或密码错误',
            request_id: 'req-login-failed'
          }
        },
        401,
        'req-login-failed'
      )
    )
    .mockResolvedValueOnce(
      jsonResponse({
        access_token: 'token-login-success',
        token_type: 'Bearer',
        expires_in: 28800,
        user: adminUser
      })
    );
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/login');
  await user.type(screen.getByLabelText('账号'), 'admin');
  await user.type(screen.getByLabelText('密码'), 'wrong-password');
  await user.click(screen.getByRole('button', { name: /登\s*录/ }));

  expect(await screen.findByText('用户名或密码错误')).toBeInTheDocument();
  expect(
    screen.getByText(/错误码：invalid_credentials.*请求 ID：req-login-failed/)
  ).toBeInTheDocument();
  expect(screen.getByRole('button', { name: /登\s*录/ })).toBeEnabled();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();

  await user.clear(screen.getByLabelText('密码'));
  await user.type(screen.getByLabelText('密码'), 'correct-password');
  await user.click(screen.getByRole('button', { name: /登\s*录/ }));

  expect(
    await screen.findByText('欢迎回来，平台管理员')
  ).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBe(
    'token-login-success'
  );
  expect(screen.getByText('运营管理端建设中')).toBeInTheDocument();
  expect(fetchMock).toHaveBeenCalledTimes(2);

  const [firstUrl, firstInit] = fetchMock.mock.calls[0];
  expect(firstUrl).toBe('/api/admin/v1/auth/login');
  expect(firstInit?.method).toBe('POST');
  expect(JSON.parse(String(firstInit?.body))).toEqual({
    identifier: 'admin',
    password: 'wrong-password'
  });

  const [secondUrl, secondInit] = fetchMock.mock.calls[1];
  expect(secondUrl).toBe('/api/admin/v1/auth/login');
  expect(JSON.parse(String(secondInit?.body))).toEqual({
    identifier: 'admin',
    password: 'correct-password'
  });
}, 15000);

it('未登录守卫重定向登录页，已有 token 时通过 /auth/me 恢复并离开登录页', async () => {
  const fetchMock = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', fetchMock);

  const first = renderApp('/');
  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(screen.getByLabelText('密码')).toBeInTheDocument();
  expect(fetchMock).not.toHaveBeenCalled();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
  first.unmount();

  window.localStorage.setItem('mf_admin_token', 'token-restored');
  fetchMock.mockResolvedValueOnce(jsonResponse(adminUser));
  renderApp('/login');

  expect(
    await screen.findByText('欢迎回来，平台管理员')
  ).toBeInTheDocument();
  expect(screen.getByText('Admin@Example.com')).toBeInTheDocument();
  expect(fetchMock).toHaveBeenCalledTimes(1);
  const [url, init] = fetchMock.mock.calls[0];
  expect(url).toBe('/api/admin/v1/auth/me');
  expect(init?.method).toBe('GET');
  expect(new Headers(init?.headers).get('Authorization')).toBe(
    'Bearer token-restored'
  );
});

it('退出登录携带 Bearer 并清理 token、用户与查询缓存后回到登录页', async () => {
  const user = userEvent.setup();
  window.localStorage.setItem('mf_admin_token', 'token-logout');
  const fetchMock = vi
    .fn<typeof fetch>()
    .mockResolvedValueOnce(jsonResponse(adminUser))
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  vi.stubGlobal('fetch', fetchMock);

  const queryClient = createAppQueryClient();
  queryClient.setQueryData(['cache-probe'], { cached: true });
  renderApp('/', queryClient);

  expect(
    await screen.findByText('欢迎回来，平台管理员')
  ).toBeInTheDocument();
  expect(queryClient.getQueryData(['cache-probe'])).toEqual({ cached: true });
  await user.click(
    screen.getByRole('button', { name: /账号菜单：平台管理员/ })
  );
  await user.click(await screen.findByRole('menuitem', { name: /退出登录/ }));

  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBeNull();
  expect(queryClient.getQueryCache().getAll()).toHaveLength(0);
  expect(queryClient.getMutationCache().getAll()).toHaveLength(0);
  expect(fetchMock).toHaveBeenCalledTimes(2);

  const [url, init] = fetchMock.mock.calls[1];
  expect(url).toBe('/api/admin/v1/auth/logout');
  expect(init?.method).toBe('POST');
  expect(new Headers(init?.headers).get('Authorization')).toBe(
    'Bearer token-logout'
  );
});

const regularAdminUser = {
  ...adminUser,
  id: 'ops-1',
  username: 'ops',
  email: 'ops@example.com',
  display_name: '运营管理员',
  role: 'admin'
};

const superAdminUser = {
  ...adminUser,
  id: 'bob-1',
  username: 'bob',
  email: 'bob@example.com',
  display_name: 'Bob',
  role: 'super_admin'
};

const aliceRecord: AdminUserRecord = {
  id: 'alice-1',
  username: 'alice',
  email: 'alice@example.com',
  display_name: 'Alice',
  role: 'admin',
  status: 'active',
  created_at: '2026-12-20T10:00:00Z',
  updated_at: '2026-12-21T12:30:00Z'
};

const bobRecord: AdminUserRecord = {
  id: 'bob-1',
  username: 'bob',
  email: 'bob@example.com',
  display_name: 'Bob',
  role: 'super_admin',
  status: 'active',
  created_at: '2026-12-20T11:00:00Z',
  updated_at: '2026-12-20T11:00:00Z'
};

const memberRecords = Array.from(
  { length: 20 },
  (_, index): AdminUserRecord => {
    const suffix = String(index + 3).padStart(2, '0');
    return {
      id: `member-${suffix}`,
      username: `member${suffix}`,
      email: `member${suffix}@example.com`,
      display_name: `成员${suffix}`,
      role: 'admin',
      status: 'active',
      created_at: '2026-12-18T08:00:00Z',
      updated_at: '2026-12-18T08:00:00Z'
    };
  }
);

it('管理员账号菜单仅超级管理员可见，普通管理员直访显示 403 且未登录跳转登录页', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-regular');
  const regularFetch = vi.fn<typeof fetch>();
  regularFetch.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', regularFetch);

  const first = renderApp('/admin-users');
  expect(await screen.findByText('仅超级管理员可访问')).toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  expect(
    regularFetch.mock.calls.some(([url]) =>
      String(url).startsWith('/api/admin/v1/admin-users')
    )
  ).toBe(false);
  first.unmount();

  window.localStorage.clear();
  const unauthFetch = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', unauthFetch);
  const second = renderApp('/admin-users');
  expect(await screen.findByLabelText('账号')).toBeInTheDocument();
  expect(unauthFetch).not.toHaveBeenCalled();
  second.unmount();

  window.localStorage.clear();
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const superFetch = vi.fn<typeof fetch>();
  superFetch.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url.startsWith('/api/admin/v1/admin-users?')) {
      return jsonResponse({
        items: [aliceRecord],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', superFetch);

  renderApp('/');
  expect(await screen.findByText('欢迎回来，Bob')).toBeInTheDocument();
  const menuItem = await screen.findByRole('menuitem', {
    name: /管理员账号/
  });
  fireEvent.click(menuItem);
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(
    superFetch.mock.calls.some(
      ([url]) =>
        String(url) === '/api/admin/v1/admin-users?page=1&page_size=20'
    )
  ).toBe(true);
});

it('超级管理员可搜索分页并查看空态', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const records: AdminUserRecord[] = [
    aliceRecord,
    bobRecord,
    ...memberRecords
  ];
  const listUrls: string[] = [];

  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url.startsWith('/api/admin/v1/admin-users?')) {
      listUrls.push(url);
      const parsed = new URL(url, 'http://localhost');
      const page = Number(parsed.searchParams.get('page') ?? '1');
      const pageSize = Number(parsed.searchParams.get('page_size') ?? '20');
      const keyword = (parsed.searchParams.get('keyword') ?? '').toLowerCase();
      const visible = records.filter((item) => item.username !== 'admin');
      const filtered = keyword
        ? visible.filter((item) =>
            `${item.username} ${item.email} ${item.display_name ?? ''}`
              .toLowerCase()
              .includes(keyword)
          )
        : visible;
      const start = (page - 1) * pageSize;
      return jsonResponse({
        items: filtered.slice(start, start + Math.min(pageSize, 4)),
        total: filtered.length,
        page,
        page_size: pageSize
      });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/admin-users');
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(listUrls[0]).toBe('/api/admin/v1/admin-users?page=1&page_size=20');
  expect(screen.getAllByText('管理员').length).toBeGreaterThan(0);
  expect(screen.getByText('超级管理员')).toBeInTheDocument();
  expect(
    screen.getByText(
      dayjs('2026-12-20T10:00:00Z').format('YYYY-MM-DD HH:mm:ss')
    )
  ).toBeInTheDocument();
  expect(
    screen.getByText(
      dayjs('2026-12-21T12:30:00Z').format('YYYY-MM-DD HH:mm:ss')
    )
  ).toBeInTheDocument();
  expect(screen.queryByText(/password_hash/)).not.toBeInTheDocument();

  fireEvent.click(screen.getByTitle('2'));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe('/api/admin/v1/admin-users?page=2&page_size=20')
  );
  expect(await screen.findByText('member21')).toBeInTheDocument();
  fireEvent.click(screen.getByTitle('1'));
  expect(await screen.findByText('alice')).toBeInTheDocument();

  const searchInput = screen.getByLabelText('搜索管理员账号');
  fireEvent.change(searchInput, { target: { value: 'ali' } });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  await waitFor(() =>
    expect(listUrls.at(-1)).toBe(
      '/api/admin/v1/admin-users?page=1&page_size=20&keyword=ali'
    )
  );
  expect(screen.getByText('alice')).toBeInTheDocument();
  expect(screen.queryByText('bob')).not.toBeInTheDocument();

  fireEvent.change(searchInput, { target: { value: 'zzz' } });
  fireEvent.click(screen.getByRole('button', { name: /搜\s*索/ }));
  expect(await screen.findByText('暂无管理员账号')).toBeInTheDocument();
}, 10000);

it('普通管理员可从顶栏修改密码并保持当前登录会话', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-ops');
  const changeBodies: ChangePasswordInput[] = [];
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input, init) => {
    const url = String(input);
    const method = init?.method ?? 'GET';
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    if (url === '/api/admin/v1/auth/change-password' && method === 'POST') {
      changeBodies.push(
        JSON.parse(String(init?.body)) as ChangePasswordInput
      );
      return new Response(null, { status: 204 });
    }
    throw new Error(`unexpected fetch ${method} ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(
    await screen.findByText('欢迎回来，运营管理员')
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  fireEvent.click(
    screen.getByRole('button', { name: /账号菜单：运营管理员/ })
  );
  fireEvent.click(
    await screen.findByRole('menuitem', { name: /修改密码/ })
  );

  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByLabelText('当前密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('新密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('确认新密码')).toHaveAttribute(
    'type',
    'password'
  );
  fireEvent.change(within(dialog).getByLabelText('当前密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('新密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'OldPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  expect(
    await within(dialog).findByText('新密码不能与当前密码相同')
  ).toBeInTheDocument();
  expect(changeBodies).toHaveLength(0);

  fireEvent.change(within(dialog).getByLabelText('新密码'), {
    target: { value: 'NewPass#2026' }
  });
  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'OtherPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  expect(
    await within(dialog).findByText('两次输入的密码不一致')
  ).toBeInTheDocument();
  expect(changeBodies).toHaveLength(0);

  fireEvent.change(within(dialog).getByLabelText('确认新密码'), {
    target: { value: 'NewPass#2026' }
  });
  fireEvent.click(
    within(dialog).getByRole('button', { name: '确认修改' })
  );
  await waitFor(() => expect(changeBodies).toHaveLength(1));
  expect(changeBodies[0]).toEqual({
    current_password: 'OldPass#2026',
    new_password: 'NewPass#2026'
  });
  expect(await screen.findByText('密码修改成功')).toBeInTheDocument();
  expect(screen.getByText('欢迎回来，运营管理员')).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBe('token-ops');
  expect(
    fetchMock.mock.calls.map(([url]) => String(url))
  ).not.toContain('/api/admin/v1/auth/logout');
  expect(Object.keys(window.localStorage)).toEqual(['mf_admin_token']);
}, 15000);

it('超级管理员侧栏分组、面包屑、页面搜索与通知空态', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-super');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(superAdminUser);
    }
    if (url === '/api/admin/v1/admin-users?page=1&page_size=20') {
      return jsonResponse({
        items: [aliceRecord],
        total: 1,
        page: 1,
        page_size: 20
      });
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(await screen.findByText('欢迎回来，Bob')).toBeInTheDocument();

  const sidebar = screen.getByRole('menu');
  expect(within(sidebar).getByText('工作台')).toBeInTheDocument();
  expect(within(sidebar).getByText('运营')).toBeInTheDocument();
  expect(within(sidebar).getByText('系统')).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /仪表盘/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /管理员账号/ })
  ).toBeInTheDocument();
  expect(
    within(sidebar).getByRole('menuitem', { name: /租户管理/ })
  ).toBeInTheDocument();

  const breadcrumb = screen.getByLabelText('面包屑');
  expect(within(breadcrumb).getByText('首页')).toBeInTheDocument();
  expect(within(breadcrumb).getByText('仪表盘')).toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: '通知' }));
  expect(await screen.findByText('暂无通知')).toBeInTheDocument();

  const searchInput = screen.getByLabelText('搜索页面');
  fireEvent.change(searchInput, { target: { value: '账号' } });
  expect(
    await screen.findByRole('option', { name: /管理员账号/ })
  ).toBeInTheDocument();
  fireEvent.keyDown(searchInput, { key: 'Enter', code: 'Enter' });
  await waitFor(() => {
    expect(within(breadcrumb).getByText('管理员账号')).toBeInTheDocument();
  });
  expect(within(breadcrumb).getByText('系统')).toBeInTheDocument();
  expect(await screen.findByText('alice@example.com')).toBeInTheDocument();
  expect(
    fetchMock.mock.calls.some(
      ([url]) =>
        String(url) === '/api/admin/v1/admin-users?page=1&page_size=20'
    )
  ).toBe(true);

  fireEvent.change(searchInput, { target: { value: '不存在页面' } });
  expect(await screen.findByText('未找到匹配页面')).toBeInTheDocument();
  expect(
    screen.queryByRole('option', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
}, 20000);

it('普通管理员 Dashboard 展示真实会话与空态，搜索不暴露超管入口并可从快捷入口改密', async () => {
  window.localStorage.setItem('mf_admin_token', 'token-ops');
  const fetchMock = vi.fn<typeof fetch>();
  fetchMock.mockImplementation(async (input) => {
    const url = String(input);
    if (url === '/api/admin/v1/auth/me') {
      return jsonResponse(regularAdminUser);
    }
    throw new Error(`unexpected fetch ${url}`);
  });
  vi.stubGlobal('fetch', fetchMock);

  renderApp('/');
  expect(
    await screen.findByText('欢迎回来，运营管理员')
  ).toBeInTheDocument();
  expect(screen.getByText('会话正常')).toBeInTheDocument();
  expect(screen.getByText('暂无最近操作记录')).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: /管理员账号管理/ })
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole('menuitem', { name: /管理员账号/ })
  ).not.toBeInTheDocument();
  expect(
    fetchMock.mock.calls.some(([url]) =>
      String(url).startsWith('/api/admin/v1/admin-users')
    )
  ).toBe(false);

  const searchInput = screen.getByLabelText('搜索页面');
  fireEvent.change(searchInput, { target: { value: '账号' } });
  expect(await screen.findByText('未找到匹配页面')).toBeInTheDocument();
  expect(
    screen.queryByRole('option', { name: /管理员账号/ })
  ).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole('button', { name: /修改密码/ }));
  const dialog = await screen.findByRole('dialog');
  expect(within(dialog).getByLabelText('当前密码')).toHaveAttribute(
    'type',
    'password'
  );
  expect(within(dialog).getByLabelText('新密码')).toBeInTheDocument();
  expect(within(dialog).getByLabelText('确认新密码')).toBeInTheDocument();
  expect(window.localStorage.getItem('mf_admin_token')).toBe('token-ops');
}, 15000);
