import type {
  AuthConfig,
  AuthNameValue,
  AuthType,
  ChannelStatus
} from '../../api/channels';

export const CHANNEL_STATUS_LABELS = {
  active: '启用',
  disabled: '停用'
} as const;

export const STATUS_OPTIONS: { label: string; value: ChannelStatus }[] = [
  { label: CHANNEL_STATUS_LABELS.active, value: 'active' },
  { label: CHANNEL_STATUS_LABELS.disabled, value: 'disabled' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export const AUTH_TYPE_OPTIONS: { label: string; value: AuthType }[] = [
  { label: '无认证', value: 'none' },
  { label: 'Bearer', value: 'bearer' },
  { label: 'API Key Header', value: 'api_key_header' },
  { label: 'Service Account (Vertex AI)', value: 'service_account' }
];

export interface ProtocolBaseUrlRow {
  protocol_code?: string;
  base_url?: string;
}

export const protocolBaseUrlsToRows = (
  map?: Record<string, string> | null
): ProtocolBaseUrlRow[] =>
  Object.entries(map ?? {}).map(([protocol_code, base_url]) => ({
    protocol_code,
    base_url
  }));

export const rowsToProtocolBaseUrls = (
  rows?: ProtocolBaseUrlRow[]
): Record<string, string> => {
  const result: Record<string, string> = {};
  for (const row of rows ?? []) {
    const code = String(row?.protocol_code ?? '').trim();
    const url = String(row?.base_url ?? '').trim();
    if (code && url) {
      result[code] = url;
    }
  }
  return result;
};

export interface AuthConfigFormValues {
  auth_type: AuthType;
  auth_header_name?: string | null;
  auth_value_prefix?: string | null;
  extra_headers?: AuthNameValue[];
  service_account_email?: string | null;
  service_account_token_uri?: string | null;
  service_account_scope?: string | null;
}

const cleanNameValues = (
  items: AuthNameValue[] | undefined
): AuthNameValue[] =>
  (items ?? []).map((item) => ({
    name: String(item?.name ?? '').trim(),
    value: String(item?.value ?? '').trim()
  }));

export const DEFAULT_AUTH_FORM_VALUES: AuthConfigFormValues = {
  auth_type: 'bearer',
  auth_header_name: 'Authorization',
  auth_value_prefix: 'Bearer ',
  extra_headers: [],
  service_account_email: '',
  service_account_token_uri: '',
  service_account_scope: ''
};

export const authConfigToFormValues = (
  config?: AuthConfig | null
): AuthConfigFormValues => ({
  auth_type: config?.auth_type ?? DEFAULT_AUTH_FORM_VALUES.auth_type,
  auth_header_name:
    config?.auth_header_name ?? DEFAULT_AUTH_FORM_VALUES.auth_header_name,
  auth_value_prefix:
    config?.auth_value_prefix ?? DEFAULT_AUTH_FORM_VALUES.auth_value_prefix,
  extra_headers: (config?.extra_headers ?? []).map((item) => ({ ...item })),
  service_account_email: config?.service_account_email ?? '',
  service_account_token_uri: config?.service_account_token_uri ?? '',
  service_account_scope: config?.service_account_scope ?? ''
});

export const toAuthConfig = (values: AuthConfigFormValues): AuthConfig => {
  const authType = values.auth_type ?? 'none';
  const hasHeader =
    authType === 'bearer' ||
    authType === 'api_key_header' ||
    authType === 'service_account';
  const config: AuthConfig = {
    auth_type: authType,
    auth_header_name: hasHeader
      ? String(values.auth_header_name ?? '').trim()
      : null,
    auth_value_prefix: hasHeader ? (values.auth_value_prefix ?? '') : null,
    extra_headers: cleanNameValues(values.extra_headers)
  };
  if (authType === 'service_account') {
    config.service_account_email = String(
      values.service_account_email ?? ''
    ).trim();
    config.service_account_token_uri = String(
      values.service_account_token_uri ?? ''
    ).trim();
    config.service_account_scope = String(
      values.service_account_scope ?? ''
    ).trim();
  }
  return config;
};
