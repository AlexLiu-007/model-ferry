import { httpClient } from './http';

export type PriceItemCostMode = 'computed' | 'mapped';
export type PriceItemStatus = 'active' | 'disabled';
export type PriceRuleAppliesTo = 'sale' | 'cost' | 'both';

export interface PriceTierLevel {
  key: string;
  when: Record<string, unknown>;
}

export interface PriceTierScheme {
  dimensions?: Record<string, unknown>;
  levels: PriceTierLevel[];
}

export interface PriceScheduleRule {
  key?: string;
  when: {
    days?: unknown;
    time?: unknown;
    holiday?: string;
  };
  multiplier_bp: number;
  applies_to?: PriceRuleAppliesTo;
}

export interface PriceSchedule {
  timezone?: string;
  holiday_calendar?: string;
  rules?: PriceScheduleRule[];
}

export interface ModelPriceItem {
  id?: string;
  item_code: string;
  per_units: number;
  prices: Record<string, number>;
  cost_prices: Record<string, number>;
  cost_mode: PriceItemCostMode;
  cost_mapping: Record<string, unknown>;
  status?: PriceItemStatus;
}

export interface ModelPriceSummary {
  id: string;
  alias_id: string;
  alias_name: string;
  version_id: string;
  version: string;
  is_active_version: boolean;
  currency: string;
  tier_scheme: PriceTierScheme;
  schedule_id: string | null;
  schedule_name: string | null;
  schedule: PriceSchedule;
  items: ModelPriceItem[];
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
  page?: number;
  pageSize?: number;
  keyword?: string;
  aliasId?: string;
  versionId?: string;
}

export interface CreateModelPriceInput {
  alias_id: string;
  version_id?: string;
  currency?: string;
  tier_scheme?: PriceTierScheme;
  schedule_id?: string | null;
  items: ModelPriceItem[];
}

export interface UpdateModelPriceInput {
  version_id?: string;
  currency?: string;
  tier_scheme?: PriceTierScheme;
  schedule_id?: string | null;
  items?: ModelPriceItem[];
}

export const PRICES_PATH = '/api/admin/v1/models/prices';

const pricePath = (id: string): string =>
  `${PRICES_PATH}/${encodeURIComponent(id)}`;

export const listPrices = ({
  page = 1,
  pageSize = 20,
  keyword,
  aliasId,
  versionId
}: ModelPriceListParams = {}): Promise<ModelPriceListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  if (aliasId) {
    query.set('alias_id', aliasId);
  }
  if (versionId) {
    query.set('version_id', versionId);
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
