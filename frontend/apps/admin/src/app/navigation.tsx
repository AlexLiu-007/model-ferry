import {
  ApartmentOutlined,
  AuditOutlined,
  ClusterOutlined,
  DashboardOutlined,
  FileSearchOutlined,
  HistoryOutlined,
  NodeIndexOutlined,
  SafetyCertificateOutlined,
  SettingOutlined,
  TagsOutlined,
  TeamOutlined,
  UserOutlined,
  WalletOutlined
} from '@ant-design/icons';
import type { ReactNode } from 'react';

export interface NavigationItem {
  key: string;
  label: string;
  path: string;
  icon: ReactNode;
  group: NavigationGroupKey;
  superAdminOnly?: boolean;
}

export type NavigationGroupKey =
  | 'workspace'
  | 'tenant_billing'
  | 'gateway'
  | 'analytics'
  | 'system';

export interface NavigationGroup {
  key: NavigationGroupKey;
  label: string;
  items: NavigationItem[];
}

const GROUP_LABELS: Record<NavigationGroupKey, string> = {
  workspace: '工作台',
  tenant_billing: '租户与财务',
  gateway: '渠道与模型',
  analytics: '用量计费',
  system: '系统'
};

export const NAV_GROUPS: NavigationGroup[] = [
  {
    key: 'workspace',
    label: GROUP_LABELS.workspace,
    items: [
      {
        key: '/',
        label: '仪表盘',
        path: '/',
        group: 'workspace',
        icon: <DashboardOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'tenant_billing',
    label: GROUP_LABELS.tenant_billing,
    items: [
      {
        key: '/tenants',
        label: '租户管理',
        path: '/tenants',
        group: 'tenant_billing',
        icon: <TeamOutlined aria-hidden="true" />
      },
      {
        key: '/users',
        label: '用户管理',
        path: '/users',
        group: 'tenant_billing',
        icon: <UserOutlined aria-hidden="true" />
      },
      {
        key: '/wallets',
        label: '钱包',
        path: '/wallets',
        group: 'tenant_billing',
        icon: <WalletOutlined aria-hidden="true" />
      },
      {
        key: '/recharges',
        label: '充值审核',
        path: '/recharges',
        group: 'tenant_billing',
        icon: <AuditOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'gateway',
    label: GROUP_LABELS.gateway,
    items: [
      {
        key: '/channels',
        label: '渠道管理',
        path: '/channels',
        group: 'gateway',
        icon: <ClusterOutlined aria-hidden="true" />
      },
      {
        key: '/models',
        label: '模型管理',
        path: '/models',
        group: 'gateway',
        icon: <ApartmentOutlined aria-hidden="true" />
      },
      {
        key: '/route-targets',
        label: '路由目标',
        path: '/route-targets',
        group: 'gateway',
        icon: <NodeIndexOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'analytics',
    label: GROUP_LABELS.analytics,
    items: [
      {
        key: '/usage-logs',
        label: '用量日志',
        path: '/usage-logs',
        group: 'analytics',
        icon: <FileSearchOutlined aria-hidden="true" />
      },
      {
        key: '/billing-items',
        label: '计费项',
        path: '/billing-items',
        group: 'analytics',
        icon: <TagsOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'system',
    label: GROUP_LABELS.system,
    items: [
      {
        key: '/admin-users',
        label: '管理员账号',
        path: '/admin-users',
        group: 'system',
        icon: <SafetyCertificateOutlined aria-hidden="true" />,
        superAdminOnly: true
      },
      {
        key: '/audit-logs',
        label: '审计日志',
        path: '/audit-logs',
        group: 'system',
        icon: <HistoryOutlined aria-hidden="true" />
      },
      {
        key: '/settings',
        label: '系统设置',
        path: '/settings',
        group: 'system',
        icon: <SettingOutlined aria-hidden="true" />
      }
    ]
  }
];

export const NAV_ITEMS: NavigationItem[] = NAV_GROUPS.flatMap(
  (group) => group.items
);

export const getVisibleNavGroups = (role?: string): NavigationGroup[] =>
  NAV_GROUPS.map((group) => ({
    ...group,
    items: group.items.filter(
      (item) => !item.superAdminOnly || role === 'super_admin'
    )
  })).filter((group) => group.items.length > 0);

export const getVisibleNavItems = (role?: string): NavigationItem[] =>
  getVisibleNavGroups(role).flatMap((group) => group.items);

export const getNavigationGroupLabel = (
  item: NavigationItem
): string => GROUP_LABELS[item.group];

export const PLACEHOLDER_NAV_ITEMS = NAV_ITEMS.filter(
  (item) =>
    item.path !== '/' &&
    item.path !== '/admin-users' &&
    item.path !== '/tenants' &&
    item.path !== '/users' &&
    item.path !== '/wallets' &&
    item.path !== '/recharges' &&
    item.path !== '/channels' &&
    item.path !== '/models' &&
    item.path !== '/route-targets' &&
    item.path !== '/usage-logs' &&
    item.path !== '/billing-items' &&
    item.path !== '/audit-logs' &&
    item.path !== '/settings'
);
