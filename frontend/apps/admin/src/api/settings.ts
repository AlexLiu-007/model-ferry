import { httpClient } from './http';
import { buildQuery } from './query';

export type SettingValue = string | boolean;
export type SettingType = 'string' | 'boolean';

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

export const CONFIG_TABLE_OPTIONS = [
  { value: 'providers', label: 'providers' },
  { value: 'channels', label: 'channels' },
  { value: 'channel_keys', label: 'channel_keys' },
  { value: 'model_aliases', label: 'model_aliases' },
  { value: 'route_targets', label: 'route_targets' },
  { value: 'model_prices', label: 'model_prices' },
  { value: 'groups', label: 'groups' }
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
