import { httpClient } from './http';

export type BillingItemStatus = 'active' | 'disabled';

export type BillingItemUnit =
  | 'token'
  | 'image'
  | 'second'
  | 'request'
  | 'page'
  | 'character'
  | 'custom';

export type BillingItemCategory =
  | 'input'
  | 'output'
  | 'cache'
  | 'media'
  | 'tool'
  | 'fixed';

export interface BillingItemSummary {
  id: string;
  code: string;
  name: string;
  unit: BillingItemUnit;
  category: BillingItemCategory;
  description: string;
  status: BillingItemStatus;
  created_at: string;
  updated_at: string;
}

export interface BillingItemListResponse {
  items: BillingItemSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface BillingItemListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: BillingItemStatus;
}

export interface CreateBillingItemInput {
  code: string;
  name: string;
  unit: BillingItemUnit;
  category: BillingItemCategory;
  description?: string;
}

export interface UpdateBillingItemInput {
  name?: string;
  unit?: BillingItemUnit;
  category?: BillingItemCategory;
  description?: string;
  status?: BillingItemStatus;
}

export const BILLING_ITEMS_PATH = '/api/admin/v1/billing-items';

const billingItemPath = (id: string): string =>
  `${BILLING_ITEMS_PATH}/${encodeURIComponent(id)}`;

export const BILLING_ITEM_UNIT_OPTIONS: {
  label: string;
  value: BillingItemUnit;
}[] = [
  { label: 'token', value: 'token' },
  { label: 'image', value: 'image' },
  { label: 'second', value: 'second' },
  { label: 'request', value: 'request' },
  { label: 'page', value: 'page' },
  { label: 'character', value: 'character' },
  { label: 'custom', value: 'custom' }
];

export const BILLING_ITEM_CATEGORY_OPTIONS: {
  label: string;
  value: BillingItemCategory;
}[] = [
  { label: 'input（输入）', value: 'input' },
  { label: 'output（输出）', value: 'output' },
  { label: 'cache（缓存）', value: 'cache' },
  { label: 'media（多模态）', value: 'media' },
  { label: 'tool（工具）', value: 'tool' },
  { label: 'fixed（固定费）', value: 'fixed' }
];

export const listBillingItems = ({
  page,
  pageSize,
  keyword,
  status
}: BillingItemListParams): Promise<BillingItemListResponse> => {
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
  return httpClient.request<BillingItemListResponse>(
    `${BILLING_ITEMS_PATH}?${query.toString()}`
  );
};

export const createBillingItem = (
  input: CreateBillingItemInput
): Promise<BillingItemSummary> =>
  httpClient.request<BillingItemSummary>(BILLING_ITEMS_PATH, {
    method: 'POST',
    body: input
  });

export const updateBillingItem = (
  id: string,
  input: UpdateBillingItemInput
): Promise<BillingItemSummary> =>
  httpClient.request<BillingItemSummary>(billingItemPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteBillingItem = (id: string): Promise<void> =>
  httpClient.request<void>(billingItemPath(id), { method: 'DELETE' });
