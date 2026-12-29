import type { AdminRole, AdminStatus } from '../../api/admin-users';

export const ROLE_LABELS: Record<AdminRole, string> = {
  admin: '管理员',
  super_admin: '超级管理员',
  operations: '运营',
  finance: '财务'
};

export const STATUS_LABELS: Record<AdminStatus, string> = {
  active: '启用',
  disabled: '停用'
};

export const ROLE_OPTIONS = [
  { label: ROLE_LABELS.admin, value: 'admin' },
  { label: ROLE_LABELS.super_admin, value: 'super_admin' },
  { label: ROLE_LABELS.operations, value: 'operations' },
  { label: ROLE_LABELS.finance, value: 'finance' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
