export const DEFAULT_TENANT_NAME = '未命名租户';

export const tenantDisplayName = (
  name?: string | null,
  slug?: string | null
): string => {
  const trimmed = name?.trim();
  if (!trimmed || trimmed === DEFAULT_TENANT_NAME || trimmed === slug) {
    return slug || '—';
  }
  return trimmed;
};

export const tenantOptionLabel = (tenant: {
  name: string;
  slug: string;
}): string => {
  const display = tenantDisplayName(tenant.name, tenant.slug);
  return display === tenant.slug ? display : `${display} (${tenant.slug})`;
};
