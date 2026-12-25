import type { PortalMeTenant } from '../api/auth';

export const DEFAULT_TENANT_NAME = '未命名租户';

export const hasCompanyInfo = (
  tenant: Pick<PortalMeTenant, 'name' | 'slug' | 'contact_email' | 'contact_phone'>
): boolean =>
  (tenant.name !== DEFAULT_TENANT_NAME && tenant.name !== tenant.slug) ||
  Boolean(tenant.contact_email) ||
  Boolean(tenant.contact_phone);
