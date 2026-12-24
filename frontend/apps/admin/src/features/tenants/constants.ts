import type { TenantStatus } from '../../api/tenants';

export const TENANT_STATUS_LABELS: Record<TenantStatus, string> = {
  active: '启用',
  disabled: '停用'
};

export const TENANT_STATUS_OPTIONS = [
  { label: TENANT_STATUS_LABELS.active, value: 'active' },
  { label: TENANT_STATUS_LABELS.disabled, value: 'disabled' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
