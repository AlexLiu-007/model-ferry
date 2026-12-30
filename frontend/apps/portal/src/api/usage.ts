import { httpClient } from './http';

export type UsageStatus = 'success' | 'error' | 'canceled';
export type UsageGroupBy = 'key' | 'model';

export interface UsageRequestItem {
  request_id: string;
  tenant_id: string;
  tenant_name: string;
  key_id: string | null;
  key_prefix: string;
  key_name: string;
  key_deleted?: boolean;
  user_id: string | null;
  model: string;
  channel_id: string | null;
  channel_name: string;
  status: UsageStatus;
  error_class: string | null;
  http_status: number | null;
  prompt_tokens: number;
  completion_tokens: number;
  cached_input_tokens: number;
  cache_write_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  currency: string;
  estimated: boolean;
  ttft_ms: number | null;
  duration_ms: number;
  attempt_count: number;
  error_message: string;
  created_at: string;
  sale_discount_bp?: number | null;
  sale_discount_source?: string | null;
  channel_discount_bp?: number | null;
}

export interface UsageAttemptItem {
  attempt_index: number;
  channel_id: string | null;
  channel_name: string;
  upstream_model: string;
  status: 'success' | 'error';
  error_class: string | null;
  http_status: number | null;
  prompt_tokens: number;
  completion_tokens: number;
  cached_input_tokens: number;
  cache_write_tokens: number;
  reasoning_tokens: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  ttft_ms: number | null;
  duration_ms: number;
  error_message: string;
  raw_usage: unknown;
  created_at: string;
}

export interface UsageRequestPricingItem {
  item_code: string;
  quantity_micro?: number;
  unit_price_micro: number;
  per_units: number;
  unit: string;
  pricing_currency?: string;
  fx_market_rate?: number;
  fx_effective_rate?: number;
  fx_markup_bp?: number;
  fx_source?: string;
  time_rule_key?: string | null;
  time_multiplier_bp?: number;
  group_multiplier_bp?: number;
  sale_discount_source?: string;
  stream?: boolean;
  output_tps?: number | null;
}

export interface UsageRequestDetail extends UsageRequestItem {
  price_snapshot: unknown;
  raw_usage: unknown;
  client_ip: string;
  user_agent: string;
  queue_ms?: number;
  entry_protocol?: string;
  protocol?: string;
  dropped_fields: string[];
  trace_id?: string;
  model_version?: string;
  config_revision?: number | null;
  pricing_currency?: string | null;
  fx_market_rate?: number | null;
  fx_effective_rate?: number | null;
  fx_markup_bp?: number | null;
  has_time_schedule?: boolean;
  items?: UsageRequestPricingItem[];
  attempts: UsageAttemptItem[];
}

export interface UsageRequestListResponse {
  items: UsageRequestItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface UsageDay {
  date: string;
  requests: number;
  tokens: number;
  cost_micro: number;
}

export interface UsageHour {
  hour: string;
  requests: number;
  tokens: number;
  avg_ttft_ms: number | null;
}

export interface UsageOverview {
  requests: number;
  success_count: number;
  error_count: number;
  canceled_count: number;
  success_rate: number;
  prompt_tokens: number;
  completion_tokens: number;
  cache_write_tokens: number;
  cached_input_tokens: number;
  cache_hit_rate: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  profit_micro: number;
  avg_ttft_ms: number;
  avg_duration_ms: number;
  days: UsageDay[];
  hours?: UsageHour[];
}

export interface UsageReportItem {
  key_id?: string;
  key_prefix?: string;
  key_name?: string;
  key_deleted?: boolean;
  model?: string;
  requests: number;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  profit_micro: number;
  sale_discount_bp_min?: number | null;
  sale_discount_bp_max?: number | null;
  sale_discount_source?: string | null;
}

export interface UsageReportResponse {
  items: UsageReportItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface UsageRequestsParams {
  keyword?: string;
  model?: string;
  status?: UsageStatus;
  key_prefix?: string;
  from?: string;
  to?: string;
  page: number;
  pageSize: number;
}

export interface UsageOverviewParams {
  from?: string;
  to?: string;
}

export interface UsageReportParams {
  from?: string;
  to?: string;
  model?: string;
  groupBy?: UsageGroupBy;
  page: number;
  pageSize: number;
}

export const USAGE_PATH = '/api/portal/v1/usage';

const buildQuery = (
  entries: Array<[string, string | number | undefined | null]>
): string => {
  const query = new URLSearchParams();
  for (const [key, value] of entries) {
    if (value === undefined || value === null || value === '') {
      continue;
    }
    query.set(key, String(value));
  }
  const serialized = query.toString();
  return serialized ? `?${serialized}` : '';
};

export const listUsageRequests = ({
  keyword,
  model,
  status,
  key_prefix,
  from,
  to,
  page,
  pageSize
}: UsageRequestsParams): Promise<UsageRequestListResponse> => {
  const query = buildQuery([
    ['page', page],
    ['page_size', pageSize],
    ['keyword', keyword?.trim()],
    ['model', model?.trim()],
    ['status', status],
    ['key_prefix', key_prefix?.trim()],
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<UsageRequestListResponse>(
    `${USAGE_PATH}/requests${query}`
  );
};

export const getUsageRequest = (
  requestId: string
): Promise<UsageRequestDetail> =>
  httpClient.request<UsageRequestDetail>(
    `${USAGE_PATH}/requests/${encodeURIComponent(requestId)}`
  );

export const getUsageOverview = ({
  from,
  to
}: UsageOverviewParams = {}): Promise<UsageOverview> => {
  const query = buildQuery([
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<UsageOverview>(`${USAGE_PATH}/overview${query}`);
};

export const getUsageReport = ({
  from,
  to,
  model,
  groupBy,
  page,
  pageSize
}: UsageReportParams): Promise<UsageReportResponse> => {
  const query = buildQuery([
    ['page', page],
    ['page_size', pageSize],
    ['group_by', groupBy],
    ['model', model],
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<UsageReportResponse>(
    `${USAGE_PATH}/report${query}`
  );
};
