import {
  AccountBookOutlined,
  AppstoreOutlined,
  BarChartOutlined,
  FileTextOutlined,
  KeyOutlined,
  LogoutOutlined,
  TeamOutlined,
  UserOutlined,
  WalletOutlined
} from '@ant-design/icons';
import {
  App,
  Avatar,
  Button,
  Layout,
  Menu,
  Tag,
  Typography,
  type MenuProps
} from 'antd';
import { useState } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { AppLogo } from '@model-ferry/shared-ui';
import {
  formatWalletBalance,
  getWallet,
  WALLET_QUERY_KEY
} from '../api/wallet';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';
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
  const { user, tenant, logout } = useAuth();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const [loggingOut, setLoggingOut] = useState(false);
  const walletQuery = useQuery({
    queryKey: WALLET_QUERY_KEY,
    queryFn: getWallet,
    refetchOnWindowFocus: true
  });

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

  const pageTitle = PAGE_TITLES[location.pathname] ?? '租户工作台';
  const tenantName = hasCompanyInfo(tenant) ? tenant.name : '租户工作台';

  return (
    <Layout className="portal-shell">
      <Sider width={236} className="portal-sidebar" theme="light" trigger={null}>
        <div className="portal-sidebar__brand">
          <AppLogo
            src="/brand/logo-lockup-light.svg"
            markSrc="/brand/logo-icon.svg"
          />
          <span className="portal-sidebar__eyebrow">TENANT CONSOLE</span>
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
        <div className="portal-sidebar__footer">
          <span className="portal-sidebar__footer-mark" aria-hidden="true" />
          <div>
            <strong>统一管理模型、密钥与用量</strong>
            <span>余额与账单实时同步，调用情况一目了然</span>
          </div>
        </div>
      </Sider>
      <Layout className="portal-main">
        <Header className="portal-header">
          <div className="portal-header__context">
            <span className="portal-header__eyebrow">租户控制台</span>
            <span className="portal-header__page">{pageTitle}</span>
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
            <div className="portal-user">
              <Avatar size={34} className="portal-user__avatar">
                {user.display_name.slice(0, 1).toUpperCase()}
              </Avatar>
              <div className="portal-user__copy">
                <Text strong>{user.display_name}</Text>
                {hasCompanyInfo(tenant) ? (
                  <Text type="secondary">{tenant.name}</Text>
                ) : null}
              </div>
            </div>
            <Button
              type="text"
              className="portal-logout"
              icon={<LogoutOutlined aria-hidden="true" />}
              loading={loggingOut}
              onClick={() => void handleLogout()}
            >
              退出登录
            </Button>
          </div>
        </Header>
        <Content className="portal-content">
          <Outlet />
        </Content>
      </Layout>
    </Layout>
  );
}
