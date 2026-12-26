import { httpClient } from './http';

export interface BillingFxOverride {
  currency: string;
  market_rate: number;
  markup_bp?: number;
}

export interface PreviewBillingInput {
  alias_id: string;
  version_id?: string;
  usage: Record<string, unknown>;
  request?: Record<string, unknown>;
  response?: Record<string, unknown>;
  protocol?: string;
  requested_at?: string;
  group_id?: string;
  fx_override?: BillingFxOverride;
}

export interface BillingChargeFx {
  market_rate?: number | string | null;
  effective_rate?: number | string | null;
  markup_bp?: number | null;
  rate_id?: string | null;
  source?: string | null;
  fetched_at?: string | null;
}

export interface BillingChargeLine {
  item_code: string;
  qty_micro: number;
  unit: string;
  level_key: string;
  unit_price_micro: number;
  per_units: number;
  amount_pricing_micro: number;
  cost_amount_pricing_micro?: number;
  time_rule_key?: string | null;
  time_multiplier_bp?: number;
  group_multiplier_bp?: number;
  mapping_miss: boolean;
  fx_rate_id?: string | null;
  fx_market_rate?: number | string | null;
  fx_effective_rate?: number | string | null;
  fx_markup_bp?: number | null;
  fx_source?: string | null;
  fx_fetched_at?: string | null;
  amount_market_cny_micro: number;
  amount_cny_micro: number;
  fx_cost_cny_micro: number;
  cost_fx_rate?: number | string | null;
  cost_amount_cny_micro: number;
  context?: Record<string, unknown>;
}

export type BillingChargeFlags =
  | string[]
  | {
      estimated?: boolean;
      incomplete?: boolean;
      mapping_miss?: boolean;
      [key: string]: unknown;
    };

export interface BillingCharge {
  alias_id?: string;
  pricing_currency: string;
  lines: BillingChargeLine[];
  total_pricing_micro: number;
  fx?: BillingChargeFx | null;
  charge_cny_micro: number;
  cost_cny_micro: number;
  margin_cny_micro: number;
  flags?: BillingChargeFlags;
  level_key?: string;
  schedule_rule_key?: string | null;
  config_revision?: number | null;
  fx_revision?: number | string | null;
}

export interface BillingPreviewResponse {
  protocol?: string;
  version?: string;
  version_id?: string;
  charge: BillingCharge;
  level_key?: string;
  schedule_rule_key?: string | null;
  mapping_misses?: unknown[];
  warnings?: unknown[];
}

export const BILLING_PREVIEW_PATH = '/api/admin/v1/billing/preview';

export const previewBilling = (
  input: PreviewBillingInput
): Promise<BillingPreviewResponse> =>
  httpClient.request<BillingPreviewResponse>(BILLING_PREVIEW_PATH, {
    method: 'POST',
    body: input
  });
