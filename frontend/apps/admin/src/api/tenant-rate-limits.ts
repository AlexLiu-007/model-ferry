import { httpClient } from './http';

export interface TenantRateLimitRecord {
  id: string;
  tenant_id: string;
  tenant_name: string;
  alias_id: string | null;
  model_name: string | null;
  rpm_limit: number | null;
  tpm_limit: number | null;
  created_at: string;
  updated_at: string;
}

export interface TenantRateLimitListResponse {
  items: TenantRateLimitRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface TenantRateLimitListParams {
  page: number;
  pageSize: number;
  keyword?: string;
}

export interface CreateTenantRateLimitInput {
  tenant_id: string;
  alias_id?: string | null;
  rpm_limit: number | null;
  tpm_limit: number | null;
}

export interface UpdateTenantRateLimitInput {
  tenant_id?: string;
  alias_id?: string | null;
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

export const TENANT_RATE_LIMITS_PATH = '/api/admin/v1/tenant-rate-limits';

const itemPath = (id: string): string =>
  `${TENANT_RATE_LIMITS_PATH}/${encodeURIComponent(id)}`;

export const listTenantRateLimits = ({
  page,
  pageSize,
  keyword
}: TenantRateLimitListParams): Promise<TenantRateLimitListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  return httpClient.request<TenantRateLimitListResponse>(
    `${TENANT_RATE_LIMITS_PATH}?${query.toString()}`
  );
};

export const createTenantRateLimit = (
  input: CreateTenantRateLimitInput
): Promise<TenantRateLimitRecord> =>
  httpClient.request<TenantRateLimitRecord>(TENANT_RATE_LIMITS_PATH, {
    method: 'POST',
    body: input
  });

export const updateTenantRateLimit = (
  id: string,
  input: UpdateTenantRateLimitInput
): Promise<TenantRateLimitRecord> =>
  httpClient.request<TenantRateLimitRecord>(itemPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteTenantRateLimit = (id: string): Promise<void> =>
  httpClient.request<void>(itemPath(id), { method: 'DELETE' });
