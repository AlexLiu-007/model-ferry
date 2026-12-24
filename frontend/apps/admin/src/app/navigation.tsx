import {
  ApartmentOutlined,
  AuditOutlined,
  ClusterOutlined,
  DashboardOutlined,
  FileSearchOutlined,
  SafetyCertificateOutlined,
  SettingOutlined,
  TeamOutlined,
  UserOutlined
} from '@ant-design/icons';
import type { ReactNode } from 'react';

export interface NavigationItem {
  key: string;
  label: string;
  path: string;
  icon: ReactNode;
  superAdminOnly?: boolean;
}

export const NAV_ITEMS: NavigationItem[] = [
  {
    key: '/',
    label: '仪表盘',
    path: '/',
    icon: <DashboardOutlined aria-hidden="true" />
  },
  {
    key: '/tenants',
    label: '租户管理',
    path: '/tenants',
    icon: <TeamOutlined aria-hidden="true" />
  },
  {
    key: '/users',
    label: '用户管理',
    path: '/users',
    icon: <UserOutlined aria-hidden="true" />
  },
  {
    key: '/recharges',
    label: '充值审核',
    path: '/recharges',
    icon: <AuditOutlined aria-hidden="true" />
  },
  {
    key: '/channels',
    label: '渠道管理',
    path: '/channels',
    icon: <ClusterOutlined aria-hidden="true" />
  },
  {
    key: '/models',
    label: '模型与路由',
    path: '/models',
    icon: <ApartmentOutlined aria-hidden="true" />
  },
  {
    key: '/usage-logs',
    label: '用量日志',
    path: '/usage-logs',
    icon: <FileSearchOutlined aria-hidden="true" />
  },
  {
    key: '/admin-users',
    label: '管理员账号',
    path: '/admin-users',
    icon: <SafetyCertificateOutlined aria-hidden="true" />,
    superAdminOnly: true
  },
  {
    key: '/settings',
    label: '系统设置',
    path: '/settings',
    icon: <SettingOutlined aria-hidden="true" />
  }
];

export const PLACEHOLDER_NAV_ITEMS = NAV_ITEMS.filter(
  (item) => item.path !== '/' && item.path !== '/admin-users'
);
