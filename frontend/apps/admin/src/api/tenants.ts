import { httpClient } from './http';

export type TenantStatus = 'active' | 'disabled';

export interface TenantRecord {
  id: string;
  name: string;
  slug: string;
  status: TenantStatus;
  contact_email: string | null;
  contact_phone: string | null;
  remark: string;
  balance: number;
  created_at: string;
  updated_at: string;
}

export interface TenantListResponse {
  items: TenantRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface TenantListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: TenantStatus;
}

export interface CreateTenantInput {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
}

export interface UpdateTenantInput {
  name?: string;
  slug?: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
  status?: TenantStatus;
}

export const TENANTS_PATH = '/api/admin/v1/tenants';

export const listTenantsRequest = ({
  page,
  pageSize,
  keyword,
  status
}: TenantListParams): Promise<TenantListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  if (status) {
    query.set('status', status);
  }
  return httpClient.request<TenantListResponse>(
    `${TENANTS_PATH}?${query.toString()}`
  );
};

export const createTenantRequest = (
  input: CreateTenantInput
): Promise<TenantRecord> =>
  httpClient.request<TenantRecord>(TENANTS_PATH, {
    method: 'POST',
    body: input
  });

export const updateTenantRequest = (
  id: string,
  input: UpdateTenantInput
): Promise<TenantRecord> =>
  httpClient.request<TenantRecord>(
    `${TENANTS_PATH}/${encodeURIComponent(id)}`,
    {
      method: 'PATCH',
      body: input
    }
  );

export const deleteTenantRequest = (id: string): Promise<void> =>
  httpClient.request<void>(`${TENANTS_PATH}/${encodeURIComponent(id)}`, {
    method: 'DELETE'
  });
