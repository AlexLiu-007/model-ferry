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
  NodeIndexOutlined,
  PercentageOutlined,
  SafetyCertificateOutlined,
  SettingOutlined,
  TagsOutlined,
  TeamOutlined,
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
  | 'finance'
  | 'gateway'
  | 'discount_rules'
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
  finance: '财务与账单',
  gateway: '渠道与模型',
  discount_rules: '折扣规则',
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
        key: '/wallets',
        label: '钱包',
        path: '/wallets',
        group: 'tenant_billing',
        icon: <WalletOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'finance',
    label: GROUP_LABELS.finance,
    items: [
      {
        key: '/recharges',
        label: '充值审核',
        path: '/recharges',
        group: 'finance',
        icon: <AuditOutlined aria-hidden="true" />
      },
      {
        key: '/billing-reports',
        label: '账单报表',
        path: '/billing-reports',
        group: 'finance',
        icon: <BarChartOutlined aria-hidden="true" />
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
        label: '模型路由',
        path: '/route-targets',
        group: 'gateway',
        icon: <NodeIndexOutlined aria-hidden="true" />
      }
    ]
  },
  {
    key: 'discount_rules',
    label: GROUP_LABELS.discount_rules,
    items: [
      {
        key: '/tenant-discounts',
        label: '租户折扣',
        path: '/tenant-discounts',
        group: 'discount_rules',
        icon: <PercentageOutlined aria-hidden="true" />
      },
      {
        key: '/fx-settings',
        label: '汇率设置',
        path: '/fx-settings',
        group: 'discount_rules',
        icon: <DollarOutlined aria-hidden="true" />
      },
      {
        key: '/billing-schedules',
        label: '时段规则',
        path: '/billing-schedules',
        group: 'discount_rules',
        icon: <ClockCircleOutlined aria-hidden="true" />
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
    item.path !== '/wallets' &&
    item.path !== '/recharges' &&
    item.path !== '/billing-reports' &&
    item.path !== '/channels' &&
    item.path !== '/models' &&
    item.path !== '/route-targets' &&
    item.path !== '/tenant-discounts' &&
    item.path !== '/fx-settings' &&
    item.path !== '/billing-schedules' &&
    item.path !== '/usage-logs' &&
    item.path !== '/billing-items' &&
    item.path !== '/audit-logs' &&
    item.path !== '/settings'
);
