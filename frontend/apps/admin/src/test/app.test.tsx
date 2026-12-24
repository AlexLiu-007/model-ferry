import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { createAppQueryClient, AppProviders } from '../app/providers';
import { AppRoutes } from '../app/router';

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
});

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
