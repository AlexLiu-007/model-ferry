import { httpClient } from './http';

export type TenantStatus = 'active' | 'disabled';
export type DisabledReason = 'manual' | 'tenant_disabled';

export interface TenantRecord {
  id: string;
  name: string;
  slug: string;
  status: TenantStatus;
  contact_email: string | null;
  contact_phone: string | null;
  owner_email?: string | null;
  owner_display_name?: string | null;
  remark: string;
  balance: number;
  group_id?: string | null;
  group_name?: string | null;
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

export interface UpdateTenantInput {
  name?: string;
  slug?: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
  status?: TenantStatus;
  group_id?: string | null;
  restore_user_ids?: string[];
}

export interface DisabledUserItem {
  id: string;
  email: string;
  display_name: string;
  role: 'owner' | 'member';
  status: TenantStatus;
  disabled_reason: DisabledReason | null;
  updated_at: string;
}

export interface DisabledUsersResponse {
  items: DisabledUserItem[];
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

export const listDisabledTenantUsers = (
  id: string
): Promise<DisabledUsersResponse> =>
  httpClient.request<DisabledUsersResponse>(
    `${TENANTS_PATH}/${encodeURIComponent(id)}/disabled-users`
  );
