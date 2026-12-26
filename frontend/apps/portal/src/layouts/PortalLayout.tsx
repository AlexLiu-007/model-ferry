import {
  AppstoreOutlined,
  BarChartOutlined,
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
  Space,
  Tag,
  Typography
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

const { Header, Content } = Layout;
const { Text } = Typography;

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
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

  const menuItems = [
    {
      key: '/usage',
      icon: <BarChartOutlined aria-hidden="true" />,
      label: '仪表盘'
    },
    {
      key: '/models',
      icon: <AppstoreOutlined aria-hidden="true" />,
      label: '模型广场'
    },
    {
      key: '/keys',
      icon: <KeyOutlined aria-hidden="true" />,
      label: 'API Key'
    },
    ...(user.role === 'owner'
      ? [
          {
            key: '/recharge',
            icon: <WalletOutlined aria-hidden="true" />,
            label: '充值'
          }
        ]
      : []),
    ...(user.role === 'owner'
      ? [
          {
            key: '/members',
            icon: <TeamOutlined aria-hidden="true" />,
            label: '成员管理'
          }
        ]
      : []),
    { key: '/profile', icon: <UserOutlined aria-hidden="true" />, label: '个人中心' }
  ];

  return (
    <Layout className="portal-shell">
      <Header className="portal-header">
        <div className="portal-header__left">
          <AppLogo src="/brand/logo-lockup-light.svg" markSrc="/brand/logo-icon.svg" />
          <Menu
            mode="horizontal"
            disabledOverflow
            selectedKeys={[location.pathname]}
            items={menuItems}
            onClick={({ key }) => navigate(key)}
            className="portal-nav"
          />
        </div>
        <Space size="middle" className="portal-header__right">
          <Space size="small" className="portal-wallet-balance">
            <Text type="secondary">余额</Text>
            <Text strong>{balanceText}</Text>
          </Space>
          <Tag color="blue">{ROLE_LABELS[user.role] ?? user.role}</Tag>
          <Space size="small" className="portal-user">
            <Avatar size="small">{user.display_name.slice(0, 1).toUpperCase()}</Avatar>
            <Text strong>{user.display_name}</Text>
            {hasCompanyInfo(tenant) ? (
              <Text type="secondary">{tenant.name}</Text>
            ) : null}
          </Space>
          <Button
            icon={<LogoutOutlined aria-hidden="true" />}
            loading={loggingOut}
            onClick={() => void handleLogout()}
          >
            退出登录
          </Button>
        </Space>
      </Header>
      <Content className="portal-content">
        <Outlet />
      </Content>
    </Layout>
  );
}
