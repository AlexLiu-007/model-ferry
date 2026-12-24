import {
  DownOutlined,
  LockOutlined,
  LogoutOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined
} from '@ant-design/icons';
import {
  App,
  Avatar,
  Button,
  Dropdown,
  Layout,
  Menu,
  Typography,
  type MenuProps
} from 'antd';
import { useState } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { AppLogo } from '@model-ferry/shared-ui';
import { formatDisplayName } from '@model-ferry/shared-utils';
import { changePasswordRequest } from '../api/auth';
import { showApiError } from '../app/feedback';
import { NAV_ITEMS } from '../app/navigation';
import { useAuth } from '../auth/useAuth';
import { ChangePasswordModal } from '../features/auth/ChangePasswordModal';

const { Header, Sider, Content } = Layout;
const { Text } = Typography;

export function AdminLayout() {
  const { user, logout } = useAuth();
  const { notification } = App.useApp();
  const location = useLocation();
  const navigate = useNavigate();
  const [collapsed, setCollapsed] = useState(false);
  const [loggingOut, setLoggingOut] = useState(false);
  const [changePasswordOpen, setChangePasswordOpen] = useState(false);
  const [changingPassword, setChangingPassword] = useState(false);

  const currentItem = NAV_ITEMS.find((item) => item.path === location.pathname);
  const menuItems = NAV_ITEMS.filter(
    (item) => !item.superAdminOnly || user?.role === 'super_admin'
  ).map(({ key, label, icon }) => ({
    key,
    label,
    icon
  }));
  const accountMenuItems: MenuProps['items'] = [
    {
      key: 'change-password',
      icon: <LockOutlined aria-hidden="true" />,
      label: '修改密码'
    },
    {
      type: 'divider'
    },
    {
      key: 'logout',
      icon: <LogoutOutlined aria-hidden="true" />,
      label: loggingOut ? '正在退出...' : '退出登录',
      disabled: loggingOut
    }
  ];

  const handleChangePassword = async (
    currentPassword: string,
    newPassword: string
  ) => {
    setChangingPassword(true);
    try {
      await changePasswordRequest({
        current_password: currentPassword,
        new_password: newPassword
      });
      notification.success({ message: '密码修改成功' });
      setChangePasswordOpen(false);
    } catch (error) {
      showApiError(notification, error, '修改密码失败');
    } finally {
      setChangingPassword(false);
    }
  };

  const handleLogout = async () => {
    if (loggingOut) {
      return;
    }
    setLoggingOut(true);
    try {
      await logout();
    } catch (error) {
      showApiError(notification, error, '退出请求失败，已清理本地登录状态');
    } finally {
      setLoggingOut(false);
      navigate('/login', { replace: true });
    }
  };

  if (!user) {
    return null;
  }

  const displayName = formatDisplayName(user.display_name, user.username);

  return (
    <Layout className="admin-shell">
      <Sider
        className="admin-sider"
        width={244}
        collapsedWidth={76}
        collapsed={collapsed}
        collapsible
        trigger={null}
        breakpoint="lg"
        onBreakpoint={(broken) => setCollapsed(broken)}
      >
        <div className="sider-brand">
          <AppLogo collapsed={collapsed} />
        </div>
        <Menu
          theme="dark"
          mode="inline"
          items={menuItems}
          selectedKeys={[location.pathname]}
          onClick={({ key }) => navigate(key)}
          className="admin-menu"
        />
        {!collapsed && (
          <div className="sider-footer">
            <span>ModelFerry Console</span>
            <small>Admin Workspace</small>
          </div>
        )}
      </Sider>
      <Layout className="admin-main">
        <Header className="admin-header">
          <div className="header-left">
            <Button
              type="text"
              className="sider-toggle"
              aria-label={collapsed ? '展开侧边栏' : '收起侧边栏'}
              icon={
                collapsed ? (
                  <MenuUnfoldOutlined aria-hidden="true" />
                ) : (
                  <MenuFoldOutlined aria-hidden="true" />
                )
              }
              onClick={() => setCollapsed((value) => !value)}
            />
            <div className="header-context">
              <Text strong>{currentItem?.label ?? '页面未找到'}</Text>
              <Text type="secondary">运营管理端</Text>
            </div>
          </div>
          <Dropdown
            trigger={['click']}
            placement="bottomRight"
            menu={{
              items: accountMenuItems,
              onClick: ({ key }) => {
                if (key === 'change-password') {
                  setChangePasswordOpen(true);
                }
                if (key === 'logout') {
                  void handleLogout();
                }
              }
            }}
          >
            <button
              type="button"
              className="user-menu-trigger"
              aria-label={`账号菜单：${displayName}，${user.email}`}
            >
              <Avatar size={36} className="user-avatar">
                {displayName.slice(0, 1).toUpperCase()}
              </Avatar>
              <span className="user-meta">
                <Text strong>{displayName}</Text>
                <Text type="secondary">{user.email}</Text>
              </span>
              <DownOutlined className="user-chevron" aria-hidden="true" />
            </button>
          </Dropdown>
        </Header>
        <Content className="admin-content">
          <Outlet />
        </Content>
      </Layout>
      <ChangePasswordModal
        open={changePasswordOpen}
        submitting={changingPassword}
        onCancel={() => setChangePasswordOpen(false)}
        onSubmit={handleChangePassword}
      />
    </Layout>
  );
}
