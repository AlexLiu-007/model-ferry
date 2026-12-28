import { httpClient } from './http';

export type TenantDiscountStatus = 'active' | 'disabled';

export interface TenantDiscountModel {
  id: string;
  alias_id: string;
  model_name: string;
}

export interface TenantDiscountGroup {
  batch_id: string;
  tenant_id: string;
  tenant_name: string;
  models: TenantDiscountModel[];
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
  items: TenantDiscountGroup[];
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

export interface CreateTenantDiscountBatchInput {
  tenant_id: string;
  alias_ids: string[];
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount_bp: number;
  status?: TenantDiscountStatus;
}

export interface UpdateTenantDiscountBatchInput {
  tenant_id?: string;
  alias_ids?: string[];
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount_bp?: number;
  status?: TenantDiscountStatus;
}

export const TENANT_DISCOUNTS_PATH = '/api/admin/v1/tenant-discounts';

const batchPath = (batchId: string): string =>
  `${TENANT_DISCOUNTS_PATH}/batches/${encodeURIComponent(batchId)}`;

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

export const createTenantDiscounts = (
  input: CreateTenantDiscountBatchInput
): Promise<TenantDiscountGroup> =>
  httpClient.request<TenantDiscountGroup>(`${TENANT_DISCOUNTS_PATH}/batch`, {
    method: 'POST',
    body: input
  });

export const updateTenantDiscountBatch = (
  batchId: string,
  input: UpdateTenantDiscountBatchInput
): Promise<TenantDiscountGroup> =>
  httpClient.request<TenantDiscountGroup>(batchPath(batchId), {
    method: 'PATCH',
    body: input
  });

export const deleteTenantDiscountBatch = (batchId: string): Promise<void> =>
  httpClient.request<void>(batchPath(batchId), { method: 'DELETE' });
