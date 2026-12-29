import { Button, Result } from 'antd';
import type { ReactNode } from 'react';
import { Navigate, Outlet, useLocation, useNavigate } from 'react-router-dom';
import { useAuth } from '../auth/useAuth';
import { getPermissionsForUser, type AdminPermission } from '../app/permissions';
import { FullPageLoader } from './FullPageLoader';

export function RequireAuth() {
  const { user, initializing } = useAuth();
  const location = useLocation();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return <Navigate to="/login" replace state={{ from: location.pathname }} />;
  }
  return <Outlet />;
}

export function RequireSuperAdmin({ children }: { children: ReactNode }) {
  const { user, initializing } = useAuth();
  const navigate = useNavigate();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return <Navigate to="/login" replace />;
  }
  if (user.role !== 'super_admin') {
    return (
      <div className="not-found-page">
        <Result
          status="403"
          title="403"
          subTitle="仅超级管理员可访问"
          extra={
            <Button type="primary" onClick={() => navigate('/')}>
              返回仪表盘
            </Button>
          }
        />
      </div>
    );
  }
  return <>{children}</>;
}

export function RequirePermission({
  permission,
  children
}: {
  permission: AdminPermission;
  children: ReactNode;
}) {
  const { user, initializing } = useAuth();
  const navigate = useNavigate();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return <Navigate to="/login" replace />;
  }
  if (!getPermissionsForUser(user).has(permission)) {
    return (
      <div className="not-found-page">
        <Result
          status="403"
          title="403"
          subTitle="当前角色无权访问该页面"
          extra={
            <Button type="primary" onClick={() => navigate('/')}>
              返回仪表盘
            </Button>
          }
        />
      </div>
    );
  }
  return <>{children}</>;
}

export function PublicOnlyRoute() {
  const { user, initializing } = useAuth();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (user) {
    return <Navigate to="/" replace />;
  }
  return <Outlet />;
}
