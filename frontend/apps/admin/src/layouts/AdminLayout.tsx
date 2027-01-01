import {
  BellOutlined,
  DesktopOutlined,
  DownOutlined,
  LockOutlined,
  LogoutOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  SearchOutlined
} from '@ant-design/icons';
import {
  App,
  AutoComplete,
  Avatar,
  Badge,
  Breadcrumb,
  Button,
  Dropdown,
  Layout,
  Menu,
  Popover,
  Typography,
  type AutoCompleteProps,
  type BreadcrumbProps,
  type MenuProps
} from 'antd';
import { useQuery } from '@tanstack/react-query';
import { Suspense, useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import {
  AppLogo,
  SessionManagerModal,
  SkipLink,
  useDocumentTitle
} from '@model-ferry/shared-ui';
import { formatDisplayName } from '@model-ferry/shared-utils';
import {
  listSessionsRequest,
  revokeOtherSessionsRequest,
  revokeSessionRequest
} from '../api/auth';
import {
  listNotifications,
  markAllNotificationsRead,
  markNotificationRead
} from '../api/notifications';
import { listRechargeOrders } from '../api/recharge';
import {
  DEFAULT_PLATFORM_NAME,
  PLATFORM_NAME_KEY,
  getSettings
} from '../api/settings';
import { showApiError } from '../app/feedback';
import {
  COLLAPSIBLE_NAV_GROUP_KEYS,
  getNavigationGroupLabel,
  getVisibleNavGroups,
  getVisibleNavItems,
  isCollapsibleNavGroup,
  NAV_ITEMS
} from '../app/navigation';
import { getPermissionsForUser } from '../app/permissions';
import { useAuth } from '../auth/useAuth';
import { ChangePasswordProvider } from '../features/auth/ChangePasswordProvider';
import { useChangePassword } from '../features/auth/ChangePasswordProvider';
import { FullPageLoader } from '../components/FullPageLoader';

const { Header, Sider, Content } = Layout;
const { Text } = Typography;

export function AdminLayout() {
  const { user } = useAuth();

  if (!user) {
    return null;
  }

  return (
    <ChangePasswordProvider>
      <AdminShell />
    </ChangePasswordProvider>
  );
}

function AdminShell() {
  const { user, logout } = useAuth();
  const { notification } = App.useApp();
  const { openChangePassword } = useChangePassword();
  const location = useLocation();
  const navigate = useNavigate();
  const [collapsed, setCollapsed] = useState(false);
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [openKeys, setOpenKeys] = useState<string[]>(COLLAPSIBLE_NAV_GROUP_KEYS);
  const [collapsedOpenKeys, setCollapsedOpenKeys] = useState<string[]>([]);
  const [loggingOut, setLoggingOut] = useState(false);
  const [searchValue, setSearchValue] = useState('');
  const [searchOpen, setSearchOpen] = useState(false);
  const [notificationOpen, setNotificationOpen] = useState(false);
  const promptedExpiryRef = useRef<string | null>(null);
  const activeNavItem = NAV_ITEMS.find(
    (item) => item.path === location.pathname
  );
  const activeCollapsibleGroupKey =
    activeNavItem && isCollapsibleNavGroup(activeNavItem.group)
      ? activeNavItem.group
      : undefined;

  useEffect(() => {
    if (!activeCollapsibleGroupKey) {
      return;
    }
    setOpenKeys((current) =>
      current.includes(activeCollapsibleGroupKey)
        ? current
        : [...current, activeCollapsibleGroupKey]
    );
  }, [activeCollapsibleGroupKey]);

  const passwordExpiry = user?.password_expiry ?? null;
  const passwordReminder = Boolean(
    passwordExpiry?.reminder_due || passwordExpiry?.change_required
  );
  useEffect(() => {
    if (
      passwordExpiry?.change_required &&
      promptedExpiryRef.current !== passwordExpiry.expires_at
    ) {
      promptedExpiryRef.current = passwordExpiry.expires_at;
      openChangePassword();
    }
  }, [openChangePassword, passwordExpiry]);

  const settingsQuery = useQuery({
    queryKey: ['settings'],
    queryFn: getSettings
  });
  const canReadRecharge = getPermissionsForUser(user).has('recharge:read');
  const pendingRechargesQuery = useQuery({
    queryKey: ['recharges', 'notification-pending'],
    queryFn: () =>
      listRechargeOrders({
        status: 'pending',
        page: 1,
        page_size: 1
      }),
    enabled: canReadRecharge
  });
  const pendingRechargeCount = pendingRechargesQuery.isSuccess
    ? pendingRechargesQuery.data.total
    : 0;
  const notificationsQuery = useQuery({
    queryKey: ['notifications'],
    queryFn: listNotifications,
    refetchInterval: 30000
  });
  const notifications = notificationsQuery.data?.items ?? [];
  const unreadNotifications = notificationsQuery.data?.unread_count ?? 0;
  const refreshNotifications = async () => {
    await notificationsQuery.refetch();
  };
  const platformNameSetting = settingsQuery.data?.items.find(
    (item) => item.key === PLATFORM_NAME_KEY
  );
  const platformName =
    typeof platformNameSetting?.value === 'string' &&
    platformNameSetting.value.trim().length > 0
      ? platformNameSetting.value
      : DEFAULT_PLATFORM_NAME;
  const knownItem = NAV_ITEMS.find(
    (item) => item.path === location.pathname
  );
  const currentItem =
    knownItem &&
    getPermissionsForUser(user).has(knownItem.requiredPermission)
      ? knownItem
      : undefined;
  useDocumentTitle(
    `${
      !user
        ? platformName
        : !knownItem
          ? '页面未找到'
          : !currentItem
            ? '无权访问'
            : currentItem.path === '/'
              ? '仪表盘'
              : currentItem.label
    } · ${platformName}`
  );

  if (!user) {
    return null;
  }

  const visibleGroups = getVisibleNavGroups(user);
  const visibleItems = getVisibleNavItems(user);

  const breadcrumbItems: BreadcrumbProps['items'] = (() => {
    if (!knownItem) {
      return [{ title: '首页' }, { title: '页面未找到' }];
    }
    if (!currentItem) {
      return [{ title: '首页' }, { title: '无权访问' }];
    }
    if (currentItem.path === '/') {
      return [{ title: '首页' }, { title: currentItem.label }];
    }
    return [
      { title: '首页' },
      { title: getNavigationGroupLabel(currentItem) },
      { title: currentItem.label }
    ];
  })();

  const menuItems: MenuProps['items'] = visibleGroups.map((group) => {
    const children = group.items.map((item) => ({
      key: item.path,
      label: item.label,
      icon: item.icon,
      title: item.label
    }));
    if (!isCollapsibleNavGroup(group.key)) {
      return {
        key: group.key,
        type: 'group',
        label: group.label,
        children
      };
    }
    return {
      key: group.key,
      type: 'submenu',
      label: group.label,
      icon: collapsed ? group.icon : undefined,
      children
    };
  });

  const handleOpenChange = (keys: string[]) => {
    if (collapsed) {
      setCollapsedOpenKeys(keys);
      return;
    }
    setOpenKeys(keys);
  };

  const searchTerm = searchValue.trim().toLowerCase();
  const searchResults = searchTerm
    ? visibleItems.filter(
        (item) =>
          item.label.toLowerCase().includes(searchTerm) ||
          item.path.toLowerCase().includes(searchTerm)
      )
    : [];

  const searchOptions: AutoCompleteProps['options'] = searchResults.map(
    (item) => ({ value: item.path, label: item.label })
  );

  const goTo = (path: string) => {
    navigate(path);
    setSearchValue('');
    setSearchOpen(false);
  };

  const handleSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'Enter') {
      return;
    }
    const first = searchResults[0];
    if (!first) {
      return;
    }
    event.preventDefault();
    goTo(first.path);
  };

  const accountMenuItems: MenuProps['items'] = [
    {
      key: 'sessions',
      icon: <DesktopOutlined aria-hidden="true" />,
      label: '登录设备'
    },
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

  const displayName = formatDisplayName(user.display_name, user.username);

  return (
    <>
      <SkipLink />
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
          <AppLogo
            collapsed={collapsed}
            src="/brand/logo-lockup-light.svg"
            markSrc="/brand/logo-icon.svg"
          />
        </div>
        <Menu
          mode="inline"
          aria-label="管理端导航"
          items={menuItems}
          selectedKeys={[location.pathname]}
          openKeys={collapsed ? collapsedOpenKeys : openKeys}
          onOpenChange={handleOpenChange}
          onClick={({ key }) => navigate(key)}
          className="admin-menu"
        />
        {!collapsed && (
          <div className="sider-footer">
            <span>Model Ferry 模渡</span>
            <small>运营管理端</small>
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
            <span className="header-platform">
              {platformName}
            </span>
            <nav aria-label="面包屑" className="header-breadcrumb">
              <Breadcrumb items={breadcrumbItems} />
            </nav>
          </div>
          <div className="header-actions">
            <label htmlFor="nav-search" className="sr-only">
              搜索页面
            </label>
            <AutoComplete
              id="nav-search"
              className="header-search"
              value={searchValue}
              options={searchOptions}
              open={searchOpen}
              filterOption={false}
              prefix={<SearchOutlined aria-hidden="true" />}
              placeholder="搜索页面"
              notFoundContent={
                <span className="nav-search-empty">未找到匹配页面</span>
              }
              onChange={(value) => {
                setSearchValue(value);
                setSearchOpen(value.trim().length > 0);
              }}
              onSelect={(value) => goTo(value)}
              onKeyDown={handleSearchKeyDown}
              onBlur={() => setSearchOpen(false)}
              optionRender={(option) => {
                const item = searchResults.find(
                  (candidate) => candidate.path === option.value
                );
                if (!item) {
                  return option.label;
                }
                return (
                  <span className="nav-search-option">
                    <span>{item.label}</span>
                    <span className="nav-search-group">
                      {getNavigationGroupLabel(item)}
                    </span>
                  </span>
                );
              }}
            />
            <Popover
              trigger="click"
              placement="bottomRight"
              arrow={false}
              open={notificationOpen}
              onOpenChange={setNotificationOpen}
              content={
                <div style={{ width: 320 }}>
                {pendingRechargeCount > 0 || passwordReminder ? (
                  <div className="notification-pending" role="status">
                    {passwordReminder && passwordExpiry && (
                      <span>
                        {passwordExpiry.expired
                          ? '登录密码已过期'
                          : passwordExpiry.must_change
                            ? '正在使用临时密码'
                            : `登录密码将在 ${passwordExpiry.days_remaining} 天后到期`}
                        <Button
                          type="link"
                          size="small"
                          onClick={() => {
                            setNotificationOpen(false);
                            openChangePassword();
                          }}
                        >
                          修改密码
                        </Button>
                      </span>
                    )}
                    {pendingRechargeCount > 0 && (
                      <span>
                        待审核充值 {pendingRechargeCount} 笔
                        <Button
                          type="link"
                          size="small"
                          onClick={() => {
                            setNotificationOpen(false);
                            navigate('/recharges');
                          }}
                        >
                          前往审核
                        </Button>
                      </span>
                    )}
                  </div>
                ) : notifications.length === 0 ? (
                  <div className="notification-empty" role="status">
                    暂无通知
                  </div>
                ) : null}
                {notifications.length > 0 ? (
                  <div style={{ marginTop: 8, borderTop: '1px solid #f0f0f0', paddingTop: 8 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 6 }}>
                      <strong style={{ fontSize: 13 }}>站内通知</strong>
                      {unreadNotifications > 0 ? (
                        <Button
                          type="link"
                          size="small"
                          onClick={() => {
                            void markAllNotificationsRead().then(refreshNotifications);
                          }}
                        >
                          全部已读
                        </Button>
                      ) : null}
                    </div>
                    {notifications.slice(0, 6).map((item) => (
                      <div
                        key={item.id}
                        style={{
                          padding: '6px 0',
                          borderBottom: '1px solid #f5f5f5',
                          opacity: item.read_at ? 0.65 : 1
                        }}
                      >
                        <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
                          <span style={{ fontWeight: item.read_at ? 400 : 600 }}>{item.title}</span>
                          {!item.read_at ? (
                            <Button
                              type="link"
                              size="small"
                              style={{ padding: 0, height: 'auto' }}
                              onClick={() => {
                                void markNotificationRead(item.id).then(refreshNotifications);
                              }}
                            >
                              已读
                            </Button>
                          ) : null}
                        </div>
                        <div style={{ fontSize: 12, color: '#666' }}>{item.body}</div>
                      </div>
                    ))}
                  </div>
                ) : null}
                </div>
              }
            >
              <Badge
                dot={Boolean(pendingRechargeCount > 0 || passwordReminder || unreadNotifications > 0)}
                offset={[-2, 2]}
              >
                <Button
                  type="text"
                  className="header-icon-btn"
                  aria-label="通知"
                  icon={<BellOutlined aria-hidden="true" />}
                />
              </Badge>
            </Popover>
            <Dropdown
              trigger={['click']}
              placement="bottomRight"
              menu={{
                items: accountMenuItems,
                onClick: ({ key }) => {
                  if (key === 'sessions') {
                    setSessionsOpen(true);
                  }
                  if (key === 'change-password') {
                    openChangePassword();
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
          </div>
        </Header>
        <Content className="admin-content">
          <main id="main-content" tabIndex={-1}>
            <Suspense fallback={<FullPageLoader />}>
              <Outlet />
            </Suspense>
          </main>
        </Content>
      </Layout>
      </Layout>
      <SessionManagerModal
        open={sessionsOpen}
        onClose={() => setSessionsOpen(false)}
        loadSessions={listSessionsRequest}
        revokeSession={revokeSessionRequest}
        revokeOtherSessions={revokeOtherSessionsRequest}
        onCurrentRevoked={() => {
          void logout().catch(() => undefined);
          navigate('/login', { replace: true });
        }}
      />
    </>
  );
}
