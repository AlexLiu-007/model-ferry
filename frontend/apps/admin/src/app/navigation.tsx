import {
  ApartmentOutlined,
  AuditOutlined,
  BarChartOutlined,
  ClockCircleOutlined,
  ClusterOutlined,
  DashboardOutlined,
  DollarOutlined,
  FileSearchOutlined,
  HistoryOutlined,
  MonitorOutlined,
  NodeIndexOutlined,
  PercentageOutlined,
  SafetyCertificateOutlined,
  SettingOutlined,
  ShopOutlined,
  TagsOutlined,
  TeamOutlined,
  ThunderboltOutlined,
  WalletOutlined
} from '@ant-design/icons';
import type { ReactNode } from 'react';
import { getPermissionsForUser, type AdminPermission } from './permissions';

export interface NavigationItem {
  key: string;
  label: string;
  path: string;
  icon: ReactNode;
  group: NavigationGroupKey;
  requiredPermission: AdminPermission;
  superAdminOnly?: boolean;
}

export type NavigationGroupKey =
  | 'workspace'
  | 'tenants'
  | 'finance'
  | 'gateway'
  | 'discount_rules'
  | 'analytics'
  | 'system';

export interface NavigationGroup {
  key: NavigationGroupKey;
  label: string;
  icon?: ReactNode;
  items: NavigationItem[];
}

const GROUP_LABELS: Record<NavigationGroupKey, string> = {
  workspace: '工作台',
  tenants: '租户',
  finance: '财务与账单',
  gateway: '渠道与模型',
  discount_rules: '定价与限流',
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
        requiredPermission: 'usage:read',
        icon: <DashboardOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'tenants',
    label: GROUP_LABELS.tenants,
    icon: <TeamOutlined aria-hidden="true" />,
    items: [
      {
        key: '/tenants',
        label: '租户管理',
        path: '/tenants',
        group: 'tenants',
        requiredPermission: 'tenant:read',
        icon: <TeamOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'finance',
    label: GROUP_LABELS.finance,
    icon: <WalletOutlined aria-hidden="true" />,
    items: [
      {
        key: '/recharges',
        label: '充值审核',
        path: '/recharges',
        group: 'finance',
        requiredPermission: 'recharge:read',
        icon: <AuditOutlined aria-hidden="true" />
      },
      {
        key: '/wallets',
        label: '钱包',
        path: '/wallets',
        group: 'finance',
        requiredPermission: 'wallet:read',
        icon: <WalletOutlined aria-hidden="true" />
      },
      {
        key: '/billing-reports',
        label: '账单报表',
        path: '/billing-reports',
        group: 'finance',
        requiredPermission: 'billing_report:read',
        icon: <BarChartOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'gateway',
    label: GROUP_LABELS.gateway,
    icon: <ClusterOutlined aria-hidden="true" />,
    items: [
      {
        key: '/providers',
        label: '供应商',
        path: '/providers',
        group: 'gateway',
        requiredPermission: 'provider:read',
        icon: <ShopOutlined aria-hidden="true" />
      },
      {
        key: '/channels',
        label: '渠道管理',
        path: '/channels',
        group: 'gateway',
        requiredPermission: 'channel:read',
        icon: <ClusterOutlined aria-hidden="true" />
      },
      {
        key: '/models',
        label: '模型管理',
        path: '/models',
        group: 'gateway',
        requiredPermission: 'model:read',
        icon: <ApartmentOutlined aria-hidden="true" />
      },
      {
        key: '/route-targets',
        label: '模型路由',
        path: '/route-targets',
        group: 'gateway',
        requiredPermission: 'route_target:read',
        icon: <NodeIndexOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'discount_rules',
    label: GROUP_LABELS.discount_rules,
    icon: <PercentageOutlined aria-hidden="true" />,
    items: [
      {
        key: '/tenant-discounts',
        label: '租户折扣',
        path: '/tenant-discounts',
        group: 'discount_rules',
        requiredPermission: 'tenant_discount:read',
        icon: <PercentageOutlined aria-hidden="true" />
      },
      {
        key: '/fx-settings',
        label: '汇率设置',
        path: '/fx-settings',
        group: 'discount_rules',
        requiredPermission: 'fx:read',
        icon: <DollarOutlined aria-hidden="true" />
      },
      {
        key: '/billing-schedules',
        label: '时段规则',
        path: '/billing-schedules',
        group: 'discount_rules',
        requiredPermission: 'schedule:read',
        icon: <ClockCircleOutlined aria-hidden="true" />
      },
      {
        key: '/tenant-rate-limits',
        label: '租户限流',
        path: '/tenant-rate-limits',
        group: 'discount_rules',
        requiredPermission: 'tenant_rate_limit:read',
        icon: <ThunderboltOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'analytics',
    label: GROUP_LABELS.analytics,
    icon: <BarChartOutlined aria-hidden="true" />,
    items: [
      {
        key: '/usage-logs',
        label: '用量日志',
        path: '/usage-logs',
        group: 'analytics',
        requiredPermission: 'usage:read',
        icon: <FileSearchOutlined aria-hidden="true" />
      },
      {
        key: '/billing-items',
        label: '计费项',
        path: '/billing-items',
        group: 'analytics',
        requiredPermission: 'billing_item:read',
        icon: <TagsOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'system',
    label: GROUP_LABELS.system,
    icon: <SettingOutlined aria-hidden="true" />,
    items: [
      {
        key: '/admin-users',
        label: '管理员账号',
        path: '/admin-users',
        group: 'system',
        requiredPermission: 'admin_user:manage',
        icon: <SafetyCertificateOutlined aria-hidden="true" />
      },
      {
        key: '/system-health',
        label: '运维监控',
        path: '/system-health',
        group: 'system',
        requiredPermission: 'config:read',
        superAdminOnly: true,
        icon: <MonitorOutlined aria-hidden="true" />
      },
      {
        key: '/audit-logs',
        label: '审计日志',
        path: '/audit-logs',
        group: 'system',
        requiredPermission: 'audit:read',
        icon: <HistoryOutlined aria-hidden="true" />
      },
      {
        key: '/settings',
        label: '系统设置',
        path: '/settings',
        group: 'system',
        requiredPermission: 'config:read',
        icon: <SettingOutlined aria-hidden="true" />
      }
    ]
  }
];

export const NAV_ITEMS: NavigationItem[] = NAV_GROUPS.flatMap(
  (group) => group.items
);

export const isCollapsibleNavGroup = (key: NavigationGroupKey): boolean =>
  key !== 'workspace';

export const COLLAPSIBLE_NAV_GROUP_KEYS = NAV_GROUPS.filter((group) =>
  isCollapsibleNavGroup(group.key)
).map((group) => group.key);

export const getVisibleNavGroups = (
  user?: { role?: string; permissions?: string[] } | null
): NavigationGroup[] => {
  const permissions = getPermissionsForUser(user);
  return NAV_GROUPS.map((group) => ({
    ...group,
    items: group.items.filter(
      (item) =>
        permissions.has(item.requiredPermission) &&
        (!item.superAdminOnly || user?.role === 'super_admin')
    )
  })).filter((group) => group.items.length > 0);
};

export const getVisibleNavItems = (
  user?: { role?: string; permissions?: string[] } | null
): NavigationItem[] =>
  getVisibleNavGroups(user).flatMap((group) => group.items);

export const getNavigationGroupLabel = (
  item: NavigationItem
): string => GROUP_LABELS[item.group];

export const PLACEHOLDER_NAV_ITEMS = NAV_ITEMS.filter(
  (item) =>
    item.path !== '/' &&
    item.path !== '/admin-users' &&
    item.path !== '/tenants' &&
    item.path !== '/wallets' &&
    item.path !== '/recharges' &&
    item.path !== '/billing-reports' &&
    item.path !== '/channels' &&
    item.path !== '/providers' &&
    item.path !== '/models' &&
    item.path !== '/route-targets' &&
    item.path !== '/tenant-discounts' &&
    item.path !== '/fx-settings' &&
    item.path !== '/billing-schedules' &&
    item.path !== '/tenant-rate-limits' &&
    item.path !== '/usage-logs' &&
    item.path !== '/billing-items' &&
    item.path !== '/audit-logs' &&
    item.path !== '/system-health' &&
    item.path !== '/settings'
);
