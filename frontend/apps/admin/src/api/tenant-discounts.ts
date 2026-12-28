import { httpClient } from './http';

export type TenantDiscountStatus = 'active' | 'disabled';

export interface TenantDiscountSummary {
  id: string;
  tenant_id: string;
  tenant_name: string;
  alias_id: string;
  model_name: string;
  channel_id: string | null;
  channel_name: string | null;
  channel_key_id: string | null;
  channel_key_label: string | null;
  discount_bp: number;
  status: TenantDiscountStatus;
  created_at: string;
  updated_at: string;
}

export interface TenantDiscountListResponse {
  items: TenantDiscountSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface TenantDiscountListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: TenantDiscountStatus;
}

export interface CreateTenantDiscountInput {
  tenant_id: string;
  alias_id: string;
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount_bp: number;
  status?: TenantDiscountStatus;
}

export interface CreateTenantDiscountBatchInput {
  tenant_id: string;
  alias_ids: string[];
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount_bp: number;
  status?: TenantDiscountStatus;
}

export interface UpdateTenantDiscountInput {
  tenant_id?: string;
  alias_id?: string;
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount_bp?: number;
  status?: TenantDiscountStatus;
}

export const TENANT_DISCOUNTS_PATH = '/api/admin/v1/tenant-discounts';

const discountPath = (id: string): string =>
  `${TENANT_DISCOUNTS_PATH}/${encodeURIComponent(id)}`;

export const listTenantDiscounts = ({
  page,
  pageSize,
  keyword,
  status
}: TenantDiscountListParams): Promise<TenantDiscountListResponse> => {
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
  return httpClient.request<TenantDiscountListResponse>(
    `${TENANT_DISCOUNTS_PATH}?${query.toString()}`
  );
};

export const createTenantDiscount = (
  input: CreateTenantDiscountInput
): Promise<TenantDiscountSummary> =>
  httpClient.request<TenantDiscountSummary>(TENANT_DISCOUNTS_PATH, {
    method: 'POST',
    body: input
  });

export const createTenantDiscounts = (
  input: CreateTenantDiscountBatchInput
): Promise<TenantDiscountSummary[]> =>
  httpClient.request<TenantDiscountSummary[]>(
    `${TENANT_DISCOUNTS_PATH}/batch`,
    {
      method: 'POST',
      body: input
    }
  );

export const updateTenantDiscount = (
  id: string,
  input: UpdateTenantDiscountInput
): Promise<TenantDiscountSummary> =>
  httpClient.request<TenantDiscountSummary>(discountPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteTenantDiscount = (id: string): Promise<void> =>
  httpClient.request<void>(discountPath(id), { method: 'DELETE' });
