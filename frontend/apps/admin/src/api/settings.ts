import { httpClient } from './http';
import { buildQuery } from './query';

export type SettingJson = Record<string, unknown>;
export type SettingValue = string | boolean | number | SettingJson;
export type SettingType = 'string' | 'boolean' | 'int' | 'json';

export interface SettingItem {
  key: string;
  value: SettingValue;
  type: SettingType;
  description: string;
  default_value: SettingValue;
  updated_by: string | null;
  updated_at: string | null;
}

export interface SettingsResponse {
  items: SettingItem[];
}

export type SettingsValues = Record<string, SettingValue>;

export interface FxMarkupSetting {
  default_bp: number;
  by_currency: Record<string, number>;
}

export interface ConfigRevisionItem {
  id: number;
  table_name: string;
  op: string;
  row_id: string | null;
  summary: string;
  author_type: string;
  detail: unknown;
  created_at: string;
}

export interface ConfigRevisionListResponse {
  items: ConfigRevisionItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface ConfigRevisionListParams {
  table_name?: string;
  from?: string;
  to?: string;
  page: number;
  pageSize: number;
}

export interface ConfigRevisionLatest {
  revision: number;
  table_name: string | null;
  op: string | null;
  summary: string | null;
  created_at: string | null;
}

export const SETTINGS_PATH = '/api/admin/v1/settings';
export const CONFIG_REVISIONS_PATH = '/api/admin/v1/config/revisions';

export const PLATFORM_NAME_KEY = 'platform_name';
export const PORTAL_REGISTRATION_KEY = 'portal_registration_enabled';
export const PORTAL_INVITE_KEY = 'portal_invite_enabled';
export const DEFAULT_PLATFORM_NAME = '模渡';

export const FX_MARKUP_KEY = 'fx_markup';
export const FX_PROVIDER_URL_KEY = 'fx_provider_url';
export const DEFAULT_FX_PROVIDER_URL =
  'https://open.er-api.com/v6/latest/USD';
export const FX_REFRESH_SECONDS_KEY = 'fx_refresh_seconds';
export const FX_STALE_SECONDS_KEY = 'fx_stale_seconds';
export const FX_MANUAL_RATES_KEY = 'fx_manual_rates';

export const PLATFORM_RATE_LIMIT_ENABLED_KEY = 'platform_rate_limit_enabled';
export const PLATFORM_DEFAULT_RPM_LIMIT_KEY = 'platform_default_rpm_limit';
export const PLATFORM_DEFAULT_TPM_LIMIT_KEY = 'platform_default_tpm_limit';
export const DEFAULT_PLATFORM_RPM_LIMIT = 100;
export const DEFAULT_PLATFORM_TPM_LIMIT = 1_000_000;

export const RECHARGE_ACCOUNT_NAME_KEY = 'recharge_account_name';
export const RECHARGE_BANK_NAME_KEY = 'recharge_bank_name';
export const RECHARGE_ACCOUNT_NUMBER_KEY = 'recharge_account_number';
export const RECHARGE_INSTRUCTIONS_KEY = 'recharge_instructions';
export const RECHARGE_ACCOUNT_NAME_MAX = 64;
export const RECHARGE_BANK_NAME_MAX = 128;
export const RECHARGE_ACCOUNT_NUMBER_MAX = 64;
export const RECHARGE_INSTRUCTIONS_MAX = 500;

export const CONFIG_TABLE_OPTIONS = [
  { value: 'providers', label: 'providers' },
  { value: 'channels', label: 'channels' },
  { value: 'channel_keys', label: 'channel_keys' },
  { value: 'model_aliases', label: 'model_aliases' },
  { value: 'route_targets', label: 'route_targets' },
  { value: 'model_prices', label: 'model_prices' },
  { value: 'model_price_items', label: 'model_price_items' },
  { value: 'billing_items', label: 'billing_items' },
  { value: 'usage_mappings', label: 'usage_mappings' },
  { value: 'billing_schedules', label: 'billing_schedules' },
  { value: 'system_settings', label: 'system_settings' },
  { value: 'tenant_rate_limits', label: 'tenant_rate_limits' }
];

export const getSettings = (): Promise<SettingsResponse> =>
  httpClient.request<SettingsResponse>(SETTINGS_PATH);

export const patchSettings = (
  values: SettingsValues
): Promise<SettingsResponse> =>
  httpClient.request<SettingsResponse>(SETTINGS_PATH, {
    method: 'PATCH',
    body: { values }
  });

export const patchFxSettings = (
  values: SettingsValues
): Promise<SettingsResponse> =>
  httpClient.request<SettingsResponse>('/api/admin/v1/fx/settings', {
    method: 'PATCH',
    body: { values }
  });

export const getConfigRevisions = ({
  table_name,
  from,
  to,
  page,
  pageSize
}: ConfigRevisionListParams): Promise<ConfigRevisionListResponse> => {
  const query = buildQuery([
    ['page', page],
    ['page_size', pageSize],
    ['table_name', table_name],
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<ConfigRevisionListResponse>(
    `${CONFIG_REVISIONS_PATH}${query}`
  );
};

export const getConfigRevisionsLatest =
  (): Promise<ConfigRevisionLatest> =>
    httpClient.request<ConfigRevisionLatest>(
      `${CONFIG_REVISIONS_PATH}/latest`
    );
