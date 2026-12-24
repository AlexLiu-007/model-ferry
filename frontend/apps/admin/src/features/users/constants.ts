import type { UserRole, UserStatus } from '../../api/users';

export const USER_STATUS_LABELS: Record<UserStatus, string> = {
  active: '启用',
  disabled: '停用'
};

export const USER_STATUS_OPTIONS = [
  { label: USER_STATUS_LABELS.active, value: 'active' },
  { label: USER_STATUS_LABELS.disabled, value: 'disabled' }
];

export const USER_ROLE_LABELS: Record<UserRole, string> = {
  owner: '租户管理员',
  member: '成员'
};

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
