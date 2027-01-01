import type { DownloadResponse } from '@model-ferry/shared-http';
import { httpClient } from './http';

export type UsageStatus = 'success' | 'error' | 'canceled';
export type UsageGroupBy = 'key' | 'tenant' | 'model' | 'channel';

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
  upstream_ttft_ms: number | null;
  queue_ms: number;
  duration_ms: number;
  error_message: string;
  raw_usage: unknown;
  perf: unknown;
  created_at: string;
}

export interface UsageRequestItemDetail {
  item_code: string;
  alias_name: string;
  upstream_model: string;
  model_version: string;
  entry_protocol: string;
  protocol: string;
  provider_id: string | null;
  provider_code: string;
  provider_name: string;
  channel_id: string | null;
  channel_name: string;
  trace_id: string;
  upstream_request_id: string;
  error_class: string | null;
  http_status: number | null;
  upstream_error: unknown;
  requested_at: string | null;
  completed_at: string | null;
  stream: boolean;
  attempt_count: number;
  queue_ms: number;
  ttft_ms: number | null;
  upstream_ttft_ms: number | null;
  duration_ms: number;
  upstream_duration_ms: number;
  output_tps: number | null;
  gateway_node: string;
  inflight_at_start: number | null;
  perf: unknown;
  quantity_micro: number;
  unit: string;
  level_key: string;
  unit_price_micro: number;
  per_units: number;
  time_rule_key: string | null;
  time_multiplier_bp: number;
  group_multiplier_bp: number;
  channel_discount_bp?: number;
  sale_discount_source?: string;
  channel_key_id?: string | null;
  channel_key_label?: string;
  pricing_currency: string;
  amount_pricing_micro: number;
  fx_rate_id: string | null;
  fx_market_rate: number;
  fx_effective_rate: number;
  fx_markup_bp: number;
  fx_source: string;
  fx_fetched_at: string | null;
  amount_market_cny_micro: number;
  amount_cny_micro: number;
  fx_cost_cny_micro: number;
  cost_amount_pricing_micro: number;
  cost_fx_rate: number;
  cost_amount_cny_micro: number;
  mapping_miss: boolean;
  snapshot: unknown;
  created_at: string;
}

export interface UsageLedgerItem {
  id: string;
  kind: string;
  amount: number;
  balance_after: number;
  idempotency_key: string;
  ref_id: string | null;
  operator_type: string | null;
  operator_id: string | null;
  note: string;
  created_at: string;
}

export interface UsageAuditItem {
  id: string;
  action: string;
  actor_type: string | null;
  actor_id: string | null;
  target_type: string | null;
  target_id: string | null;
  detail: unknown;
  created_at: string;
}

export interface UsageRequestDetail extends UsageRequestItem {
  price_snapshot: unknown;
  raw_usage: unknown;
  trace_id: string;
  upstream_model: string;
  provider_id: string | null;
  provider_code: string;
  upstream_request_id: string;
  upstream_ttft_ms: number | null;
  queue_ms: number;
  gateway_node: string;
  inflight_at_start: number | null;
  perf: unknown;
  dropped_fields: string[];
  config_revision: number | null;
  pricing_currency: string | null;
  fx_market_rate: number | null;
  fx_effective_rate: number | null;
  fx_markup_bp: number | null;
  fx_source: string | null;
  fx_fetched_at: string | null;
  entry_protocol: string;
  protocol: string;
  client_ip: string;
  user_agent: string;
  model_version: string;
  version_id: string | null;
  has_time_schedule?: boolean;
  attempts: UsageAttemptItem[];
  items: UsageRequestItemDetail[];
  ledger?: UsageLedgerItem[];
  audit?: UsageAuditItem[];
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
  upstream_cost_micro?: number;
  profit_micro?: number;
}

export interface UsageChannel {
  channel_id: string | null;
  channel_name: string;
  requests: number;
  success_count: number;
  error_count: number;
  avg_ttft_ms: number | null;
  avg_duration_ms: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  profit_micro: number;
}

export interface UsageOverview {
  requests: number;
  success_count: number;
  error_count: number;
  canceled_count: number;
  success_rate: number;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  cost_micro: number;
  upstream_cost_micro: number;
  profit_micro: number;
  avg_ttft_ms: number;
  avg_duration_ms: number;
  days: UsageDay[];
  channels?: UsageChannel[];
}

export interface UsageReportItem {
  key_id?: string;
  key_prefix?: string;
  key_name?: string;
  key_deleted?: boolean;
  tenant_id?: string;
  tenant_name?: string;
  model?: string;
  channel_id?: string;
  channel_name?: string;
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
  tenant_id?: string;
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
  tenant_id?: string;
  model?: string;
  groupBy?: UsageGroupBy;
  page: number;
  pageSize: number;
}

export const USAGE_PATH = '/api/admin/v1/usage';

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
  tenant_id,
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
    ['tenant_id', tenant_id],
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

export interface UsageModelsResponse {
  items: string[];
}

export const getUsageModels = (): Promise<UsageModelsResponse> =>
  httpClient.request<UsageModelsResponse>(`${USAGE_PATH}/models`);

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
  tenant_id,
  model,
  groupBy,
  page,
  pageSize
}: UsageReportParams): Promise<UsageReportResponse> => {
  const query = buildQuery([
    ['page', page],
    ['page_size', pageSize],
    ['group_by', groupBy],
    ['tenant_id', tenant_id],
    ['model', model],
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<UsageReportResponse>(
    `${USAGE_PATH}/report${query}`
  );
};

export interface UsageReportExportParams {
  from?: string;
  to?: string;
  tenant_id?: string;
  model?: string;
  groupBy?: UsageGroupBy;
}

export const exportUsageReport = ({
  from,
  to,
  tenant_id,
  model,
  groupBy
}: UsageReportExportParams): Promise<DownloadResponse> => {
  const query = buildQuery([
    ['from', from],
    ['to', to],
    ['tenant_id', tenant_id],
    ['model', model],
    ['group_by', groupBy]
  ]);
  return httpClient.download(`${USAGE_PATH}/report/export${query}`);
};
