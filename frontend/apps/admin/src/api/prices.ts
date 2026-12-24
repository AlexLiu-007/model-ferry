import { httpClient } from './http';

export interface ModelPriceSummary {
  id: string;
  alias_id: string;
  alias_name: string;
  currency: string;
  sale_input_per_million: number;
  sale_output_per_million: number;
  sale_cached_input_per_million: number;
  sale_cache_write_per_million: number;
  sale_reasoning_per_million: number;
  cost_input_per_million: number;
  cost_output_per_million: number;
  cost_cached_input_per_million: number;
  cost_cache_write_per_million: number;
  cost_reasoning_per_million: number;
  per_request: number;
  tiers: unknown[];
  created_at: string;
  updated_at: string;
}

export interface ModelPriceListResponse {
  items: ModelPriceSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface ModelPriceListParams {
  page: number;
  pageSize: number;
  keyword?: string;
}

export interface CreateModelPriceInput {
  alias_id: string;
  currency?: string;
  sale_input_per_million?: number;
  sale_output_per_million?: number;
  sale_cached_input_per_million?: number;
  sale_cache_write_per_million?: number;
  sale_reasoning_per_million?: number;
  cost_input_per_million?: number;
  cost_output_per_million?: number;
  cost_cached_input_per_million?: number;
  cost_cache_write_per_million?: number;
  cost_reasoning_per_million?: number;
  per_request?: number;
  tiers?: unknown;
}

export interface UpdateModelPriceInput {
  currency?: string;
  sale_input_per_million?: number;
  sale_output_per_million?: number;
  sale_cached_input_per_million?: number;
  sale_cache_write_per_million?: number;
  sale_reasoning_per_million?: number;
  cost_input_per_million?: number;
  cost_output_per_million?: number;
  cost_cached_input_per_million?: number;
  cost_cache_write_per_million?: number;
  cost_reasoning_per_million?: number;
  per_request?: number;
  tiers?: unknown;
}

export const PRICES_PATH = '/api/admin/v1/prices';

const pricePath = (id: string): string =>
  `${PRICES_PATH}/${encodeURIComponent(id)}`;

export const listPrices = ({
  page,
  pageSize,
  keyword
}: ModelPriceListParams): Promise<ModelPriceListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  return httpClient.request<ModelPriceListResponse>(
    `${PRICES_PATH}?${query.toString()}`
  );
};

export const getPrice = (id: string): Promise<ModelPriceSummary> =>
  httpClient.request<ModelPriceSummary>(pricePath(id));

export const createPrice = (
  input: CreateModelPriceInput
): Promise<ModelPriceSummary> =>
  httpClient.request<ModelPriceSummary>(PRICES_PATH, {
    method: 'POST',
    body: input
  });

export const updatePrice = (
  id: string,
  input: UpdateModelPriceInput
): Promise<ModelPriceSummary> =>
  httpClient.request<ModelPriceSummary>(pricePath(id), {
    method: 'PATCH',
    body: input
  });

export const deletePrice = (id: string): Promise<void> =>
  httpClient.request<void>(pricePath(id), { method: 'DELETE' });
