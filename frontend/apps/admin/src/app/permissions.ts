import type { AdminRole } from '../api/admin-users';

export type { AdminRole };

export type AdminPermission =
  | 'admin_user:manage'
  | 'settings:manage'
  | 'fx:read'
  | 'fx:manage'
  | 'schedule:read'
  | 'schedule:manage'
  | 'tenant:read'
  | 'tenant:manage'
  | 'tenant:delete'
  | 'tenant_key:read'
  | 'tenant_key:manage'
  | 'user:manage'
  | 'user:delete'
  | 'wallet:read'
  | 'wallet:adjust'
  | 'recharge:read'
  | 'recharge:review'
  | 'billing_report:read'
  | 'channel:read'
  | 'channel:manage'
  | 'channel:cost_manage'
  | 'provider:read'
  | 'provider:manage'
  | 'model:read'
  | 'model:manage'
  | 'model_version:read'
  | 'model_discount:read'
  | 'model_discount:manage'
  | 'model_price:read'
  | 'model_price:manage'
  | 'route_target:read'
  | 'route_target:manage'
  | 'tenant_discount:read'
  | 'tenant_discount:manage'
  | 'tenant_rate_limit:read'
  | 'tenant_rate_limit:manage'
  | 'usage:read'
  | 'usage:financial'
  | 'billing_item:read'
  | 'billing_item:manage'
  | 'usage_mapping:read'
  | 'usage_mapping:manage'
  | 'audit:read'
  | 'config:read';

export const ROLE_LABELS: Record<string, string> = {
  super_admin: '超级管理员',
  admin: '管理员',
  operations: '运营',
  finance: '财务'
};

export const ROLE_OPTIONS: Array<{ label: string; value: AdminRole }> = [
  { label: ROLE_LABELS.admin, value: 'admin' },
  { label: ROLE_LABELS.super_admin, value: 'super_admin' },
  { label: ROLE_LABELS.operations, value: 'operations' },
  { label: ROLE_LABELS.finance, value: 'finance' }
];

const ALL_ADMIN_PERMISSIONS: AdminPermission[] = [
  'fx:read',
  'schedule:read',
  'tenant:read',
  'tenant:manage',
  'tenant:delete',
  'tenant_key:read',
  'tenant_key:manage',
  'user:manage',
  'user:delete',
  'wallet:read',
  'wallet:adjust',
  'recharge:read',
  'recharge:review',
  'billing_report:read',
  'channel:read',
  'channel:manage',
  'channel:cost_manage',
  'provider:read',
  'provider:manage',
  'model:read',
  'model:manage',
  'model_version:read',
  'model_discount:read',
  'model_discount:manage',
  'model_price:read',
  'model_price:manage',
  'route_target:read',
  'route_target:manage',
  'tenant_discount:read',
  'tenant_discount:manage',
  'tenant_rate_limit:read',
  'tenant_rate_limit:manage',
  'usage:read',
  'usage:financial',
  'billing_item:read',
  'billing_item:manage',
  'usage_mapping:read',
  'audit:read',
  'config:read'
];

const ROLE_PERMISSIONS: Record<AdminRole, AdminPermission[]> = {
  super_admin: [
    'admin_user:manage',
    'settings:manage',
    'fx:manage',
    'schedule:manage',
    ...ALL_ADMIN_PERMISSIONS,
    'usage_mapping:manage'
  ],
  admin: ALL_ADMIN_PERMISSIONS,
  operations: [
    'tenant:read',
    'tenant:manage',
    'tenant_key:read',
    'tenant_rate_limit:read',
    'tenant_rate_limit:manage',
    'user:manage',
    'channel:read',
    'channel:manage',
    'provider:read',
    'model:read',
    'model:manage',
    'model_version:read',
    'route_target:read',
    'route_target:manage',
    'usage:read'
  ],
  finance: [
    'fx:read',
    'fx:manage',
    'schedule:read',
    'schedule:manage',
    'tenant:read',
    'wallet:read',
    'wallet:adjust',
    'recharge:read',
    'recharge:review',
    'billing_report:read',
    'channel:read',
    'channel:cost_manage',
    'provider:read',
    'model:read',
    'model_version:read',
    'model_discount:read',
    'model_discount:manage',
    'model_price:read',
    'model_price:manage',
    'tenant_discount:read',
    'tenant_discount:manage',
    'tenant_rate_limit:read',
    'usage:read',
    'usage:financial',
    'billing_item:read',
    'billing_item:manage',
    'usage_mapping:read',
    'audit:read'
  ]
};

export const getPermissionsForUser = (
  user?: { role?: string; permissions?: string[] } | null
): Set<string> => {
  if (!user) {
    return new Set();
  }
  if (Array.isArray(user.permissions) && user.permissions.length > 0) {
    return new Set(user.permissions);
  }
  return new Set(ROLE_PERMISSIONS[user.role as AdminRole] ?? []);
};

export const hasPermission = (
  user: { role?: string; permissions?: string[] } | null | undefined,
  permission: AdminPermission
): boolean => getPermissionsForUser(user).has(permission);
