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
  { label: 'API Key Header', value: 'api_key_header' }
];

export interface AuthConfigFormValues {
  auth_type: AuthType;
  auth_header_name?: string | null;
  auth_value_prefix?: string | null;
  extra_headers?: AuthNameValue[];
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
  extra_headers: []
};

export const authConfigToFormValues = (
  config?: AuthConfig | null
): AuthConfigFormValues => ({
  auth_type: config?.auth_type ?? DEFAULT_AUTH_FORM_VALUES.auth_type,
  auth_header_name:
    config?.auth_header_name ?? DEFAULT_AUTH_FORM_VALUES.auth_header_name,
  auth_value_prefix:
    config?.auth_value_prefix ?? DEFAULT_AUTH_FORM_VALUES.auth_value_prefix,
  extra_headers: (config?.extra_headers ?? []).map((item) => ({ ...item }))
});

export const toAuthConfig = (values: AuthConfigFormValues): AuthConfig => {
  const authType = values.auth_type ?? 'none';
  const hasHeader = authType === 'bearer' || authType === 'api_key_header';
  return {
    auth_type: authType,
    auth_header_name: hasHeader
      ? String(values.auth_header_name ?? '').trim()
      : null,
    auth_value_prefix: hasHeader ? (values.auth_value_prefix ?? '') : null,
    extra_headers: cleanNameValues(values.extra_headers)
  };
};
