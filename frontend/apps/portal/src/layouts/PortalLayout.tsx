import {
  AccountBookOutlined,
  AppstoreOutlined,
  BarChartOutlined,
  BellOutlined,
  DesktopOutlined,
  DownOutlined,
  FileTextOutlined,
  KeyOutlined,
  LockOutlined,
  LogoutOutlined,
  TeamOutlined,
  UserOutlined,
  WalletOutlined
} from '@ant-design/icons';
import {
  App,
  Avatar,
  Badge,
  Button,
  Dropdown,
  Layout,
  Menu,
  Popover,
  Tag,
  Typography,
  type MenuProps
} from 'antd';
import { Suspense, useEffect, useRef, useState } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  AppLogo,
  SessionManagerModal,
  SkipLink,
  useDocumentTitle
} from '@model-ferry/shared-ui';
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
import {
  formatWalletBalance,
  getWallet,
  WALLET_QUERY_KEY
} from '../api/wallet';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';
import { FullPageLoader } from '../components/FullPageLoader';
import {
  ChangePasswordProvider,
  useChangePassword
} from '../features/auth/ChangePasswordProvider';
import { hasCompanyInfo } from '../utils/tenant';

const { Header, Content, Sider } = Layout;
const { Text } = Typography;

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
};

const PAGE_TITLES: Record<string, string> = {
  '/usage': '仪表盘',
  '/requests': '请求日志',
  '/bills': '用量账单',
  '/models': '模型广场',
  '/keys': 'API Key',
  '/recharge': '充值',
  '/members': '成员管理',
  '/profile': '个人中心'
};

export function PortalLayout() {
  return (
    <ChangePasswordProvider>
      <PortalLayoutContent />
    </ChangePasswordProvider>
  );
}

function PortalLayoutContent() {
  const { user, tenant, logout } = useAuth();
  const { openChangePassword } = useChangePassword();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const [loggingOut, setLoggingOut] = useState(false);
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [notificationOpen, setNotificationOpen] = useState(false);
  const promptedExpiryRef = useRef<string | null>(null);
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
  const walletQuery = useQuery({
    queryKey: WALLET_QUERY_KEY,
    queryFn: getWallet,
    staleTime: 0,
    refetchOnWindowFocus: true
  });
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
  useDocumentTitle(
    `${PAGE_TITLES[location.pathname] ?? '页面未找到'} · Model Ferry 模渡`
  );

  if (!user || !tenant) {
    return null;
  }

  const balanceText = walletQuery.data
    ? formatWalletBalance(walletQuery.data)
    : '—';

  const handleLogout = async () => {
    setLoggingOut(true);
    try {
      await logout();
      navigate('/login', { replace: true });
    } catch (error) {
      showApiError(notification, error, '退出登录失败');
      navigate('/login', { replace: true });
    } finally {
      setLoggingOut(false);
    }
  };

  const isOwner = user.role === 'owner';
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
  const menuItems: MenuProps['items'] = [
    {
      type: 'group',
      label: '工作台',
      children: [
        {
          key: '/usage',
          icon: <BarChartOutlined aria-hidden="true" />,
          label: '仪表盘'
        }
      ]
    },
    {
      type: 'group',
      label: '用量分析',
      children: [
        {
          key: '/requests',
          icon: <FileTextOutlined aria-hidden="true" />,
          label: '请求日志'
        },
        {
          key: '/bills',
          icon: <AccountBookOutlined aria-hidden="true" />,
          label: '用量账单'
        }
      ]
    },
    {
      type: 'group',
      label: '模型与访问',
      children: [
        {
          key: '/models',
          icon: <AppstoreOutlined aria-hidden="true" />,
          label: '模型广场'
        },
        {
          key: '/keys',
          icon: <KeyOutlined aria-hidden="true" />,
          label: 'API Key'
        }
      ]
    },
    ...(isOwner
      ? [
          {
            type: 'group' as const,
            label: '财务与团队',
            children: [
              {
                key: '/recharge',
                icon: <WalletOutlined aria-hidden="true" />,
                label: '充值'
              },
              {
                key: '/members',
                icon: <TeamOutlined aria-hidden="true" />,
                label: '成员管理'
              }
            ]
          }
        ]
      : []),
    {
      type: 'group',
      label: '账户',
      children: [
        {
          key: '/profile',
          icon: <UserOutlined aria-hidden="true" />,
          label: '个人中心'
        }
      ]
    }
  ];

  const tenantName = hasCompanyInfo(tenant) ? tenant.name : '租户工作台';

  return (
    <>
      <SkipLink />
      <Layout className="portal-shell">
      <Sider width={236} className="portal-sidebar" theme="light" trigger={null}>
        <div className="portal-sidebar__brand">
          <AppLogo
            src="/brand/logo-lockup-light.svg"
            markSrc="/brand/logo-icon.svg"
          />
        </div>
        <div className="portal-tenant-card">
          <div className="portal-tenant-card__avatar" aria-hidden="true">
            {tenantName.slice(0, 1).toUpperCase()}
          </div>
          <div className="portal-tenant-card__meta">
            <span className="portal-tenant-card__label">当前租户</span>
            <strong className="portal-tenant-card__name" title={tenantName}>
              {tenantName}
            </strong>
            <Tag color="blue" bordered={false}>
              {ROLE_LABELS[user.role] ?? user.role}
            </Tag>
          </div>
        </div>
        <nav className="portal-sidebar__nav" aria-label="门户主导航">
          <Menu
            mode="inline"
            selectedKeys={[location.pathname]}
            items={menuItems}
            onClick={({ key }) => navigate(key)}
            className="portal-nav"
          />
        </nav>
      </Sider>
      <Layout className="portal-main">
        <Header className="portal-header">
          <div className="portal-header__context">
            <span className="portal-header__eyebrow">租户控制台</span>
            <span className="portal-header__page">
              {PAGE_TITLES[location.pathname] ?? '工作台'}
            </span>
          </div>
          <div className="portal-header__right">
            <div className="portal-wallet-balance">
              <div className="portal-wallet-balance__copy">
                <span>账户余额</span>
                <strong>{balanceText}</strong>
              </div>
              {isOwner ? (
                <Button
                  size="small"
                  type="primary"
                  ghost
                  onClick={() => navigate('/recharge')}
                >
                  去充值
                </Button>
              ) : null}
            </div>
            <Popover
              trigger="click"
              placement="bottomRight"
              arrow={false}
              open={notificationOpen}
              onOpenChange={setNotificationOpen}
              content={
                <div style={{ width: 320 }}>
                {passwordReminder && passwordExpiry ? (
                  <div className="portal-notification-pending" role="status">
                    <span>
                      {passwordExpiry.expired
                        ? '登录密码已过期'
                        : passwordExpiry.must_change
                          ? '正在使用临时密码'
                          : `登录密码将在 ${passwordExpiry.days_remaining} 天后到期`}
                    </span>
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
                  </div>
                ) : notifications.length === 0 ? (
                  <div className="portal-notification-empty" role="status">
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
              <Badge dot={passwordReminder || unreadNotifications > 0} offset={[-2, 2]}>
                <Button
                  type="text"
                  className="portal-notify-btn"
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
                className="portal-user portal-user-trigger"
                aria-label={`账号菜单：${user.display_name}，${user.email}`}
              >
                <Avatar size={34} className="portal-user__avatar">
                  {user.display_name.slice(0, 1).toUpperCase()}
                </Avatar>
                <span className="portal-user__copy">
                  <Text strong>{user.display_name}</Text>
                </span>
                <DownOutlined
                  className="portal-user__chevron"
                  aria-hidden="true"
                />
              </button>
            </Dropdown>
          </div>
        </Header>
        <Content className="portal-content">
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
