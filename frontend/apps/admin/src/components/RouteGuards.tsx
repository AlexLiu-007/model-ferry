import { LockOutlined } from '@ant-design/icons';
import { Button, Result } from 'antd';
import type { ReactNode } from 'react';
import { Navigate, Outlet, useLocation, useNavigate } from 'react-router-dom';
import { useAuth } from '../auth/useAuth';
import { getPermissionsForUser, type AdminPermission } from '../app/permissions';
import { FullPageLoader } from './FullPageLoader';

function ForbiddenResult({
  message,
  onBack
}: {
  message: string;
  onBack: () => void;
}) {
  return (
    <div className="not-found-page">
      <Result
        icon={
          <LockOutlined
            className="forbidden-result-icon"
            aria-hidden="true"
          />
        }
        title="403"
        subTitle={message}
        extra={
          <Button type="primary" onClick={onBack}>
            返回仪表盘
          </Button>
        }
      />
    </div>
  );
}

export function RequireAuth() {
  const { user, initializing } = useAuth();
  const location = useLocation();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return (
      <Navigate
        to="/login"
        replace
        state={{ from: `${location.pathname}${location.search}` }}
      />
    );
  }
  return <Outlet />;
}

export function RequireSuperAdmin({ children }: { children: ReactNode }) {
  const { user, initializing } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return (
      <Navigate
        to="/login"
        replace
        state={{ from: `${location.pathname}${location.search}` }}
      />
    );
  }
  if (user.role !== 'super_admin') {
    return (
      <ForbiddenResult
        message="仅超级管理员可访问"
        onBack={() => navigate('/')}
      />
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
  const location = useLocation();

  if (initializing) {
    return <FullPageLoader />;
  }
  if (!user) {
    return (
      <Navigate
        to="/login"
        replace
        state={{ from: `${location.pathname}${location.search}` }}
      />
    );
  }
  if (!getPermissionsForUser(user).has(permission)) {
    return (
      <ForbiddenResult
        message="当前角色无权访问该页面"
        onBack={() => navigate('/')}
      />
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
