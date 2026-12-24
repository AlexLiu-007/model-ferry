import { httpClient } from './http';

export type VirtualKeyStatus = 'active' | 'disabled';

export interface VirtualKeySummary {
  id: string;
  name: string;
  key_prefix: string;
  status: VirtualKeyStatus;
  created_by: string;
  created_by_name: string;
  assigned_user_id: string | null;
  assigned_user_name: string | null;
  last_used_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface TenantKeyListResponse {
  items: VirtualKeySummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface TenantKeyListParams {
  status?: VirtualKeyStatus;
  page: number;
  pageSize: number;
}

export const listTenantKeys = (
  tenantId: string,
  { status, page, pageSize }: TenantKeyListParams
): Promise<TenantKeyListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (status) {
    query.set('status', status);
  }
  return httpClient.request<TenantKeyListResponse>(
    `/api/admin/v1/tenants/${encodeURIComponent(tenantId)}/keys?${query.toString()}`
  );
};

export const updateTenantKey = (
  tenantId: string,
  keyId: string,
  input: { status: VirtualKeyStatus }
): Promise<VirtualKeySummary> =>
  httpClient.request<VirtualKeySummary>(
    `/api/admin/v1/tenants/${encodeURIComponent(tenantId)}/keys/${encodeURIComponent(keyId)}`,
    {
      method: 'PATCH',
      body: input
    }
  );
