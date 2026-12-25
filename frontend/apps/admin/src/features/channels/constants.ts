import type { ChannelStatus, PriorityGroup } from '../../api/channels';
import type {
  AuthConfig,
  AuthNameValue,
  AuthType
} from '../../api/providers';

export const CHANNEL_STATUS_LABELS = {
  active: '启用',
  disabled: '停用'
} as const;

export const STATUS_OPTIONS: { label: string; value: ChannelStatus }[] = [
  { label: CHANNEL_STATUS_LABELS.active, value: 'active' },
  { label: CHANNEL_STATUS_LABELS.disabled, value: 'disabled' }
];

export const PRIORITY_GROUP_LABELS = {
  primary: 'primary',
  fallback: 'fallback'
} as const;

export const PRIORITY_GROUP_OPTIONS: {
  label: string;
  value: PriorityGroup;
}[] = [
  { label: 'primary（主用）', value: 'primary' },
  { label: 'fallback（备用）', value: 'fallback' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export const AUTH_TYPE_OPTIONS: { label: string; value: AuthType }[] = [
  { label: '无认证', value: 'none' },
  { label: 'Bearer', value: 'bearer' },
  { label: 'API Key Header', value: 'api_key_header' },
  { label: 'Query 参数', value: 'query' }
];

export interface AuthPreset {
  value: string;
  label: string;
  config: AuthConfig;
}

export const AUTH_PRESETS: AuthPreset[] = [
  {
    value: 'openai',
    label: 'OpenAI',
    config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      auth_query_name: null,
      extra_headers: [],
      extra_query: []
    }
  },
  {
    value: 'anthropic',
    label: 'Anthropic',
    config: {
      auth_type: 'api_key_header',
      auth_header_name: 'x-api-key',
      auth_value_prefix: '',
      auth_query_name: null,
      extra_headers: [{ name: 'anthropic-version', value: '2023-06-01' }],
      extra_query: []
    }
  },
  {
    value: 'azure',
    label: 'Azure OpenAI',
    config: {
      auth_type: 'api_key_header',
      auth_header_name: 'api-key',
      auth_value_prefix: '',
      auth_query_name: null,
      extra_headers: [],
      extra_query: [{ name: 'api-version', value: '2024-02-01' }]
    }
  },
  {
    value: 'gemini',
    label: 'Gemini',
    config: {
      auth_type: 'api_key_header',
      auth_header_name: 'x-goog-api-key',
      auth_value_prefix: '',
      auth_query_name: null,
      extra_headers: [],
      extra_query: []
    }
  },
  {
    value: 'qwen',
    label: '通义',
    config: {
      auth_type: 'bearer',
      auth_header_name: 'Authorization',
      auth_value_prefix: 'Bearer ',
      auth_query_name: null,
      extra_headers: [],
      extra_query: []
    }
  },
  {
    value: 'custom',
    label: '自定义',
    config: {
      auth_type: 'none',
      auth_header_name: null,
      auth_value_prefix: null,
      auth_query_name: null,
      extra_headers: [],
      extra_query: []
    }
  }
];

export const AUTH_PRESET_OPTIONS = AUTH_PRESETS.map(({ value, label }) => ({
  value,
  label
}));

export interface AuthConfigFormValues {
  auth_type: AuthType;
  auth_header_name?: string | null;
  auth_value_prefix?: string | null;
  auth_query_name?: string | null;
  extra_headers?: AuthNameValue[];
  extra_query?: AuthNameValue[];
}

const cleanNameValues = (
  items: AuthNameValue[] | undefined
): AuthNameValue[] =>
  (items ?? []).map((item) => ({
    name: String(item?.name ?? '').trim(),
    value: String(item?.value ?? '').trim()
  }));

export const authConfigToFormValues = (
  config?: AuthConfig | null
): AuthConfigFormValues => ({
  auth_type: config?.auth_type ?? 'none',
  auth_header_name: config?.auth_header_name ?? '',
  auth_value_prefix: config?.auth_value_prefix ?? '',
  auth_query_name: config?.auth_query_name ?? '',
  extra_headers: (config?.extra_headers ?? []).map((item) => ({ ...item })),
  extra_query: (config?.extra_query ?? []).map((item) => ({ ...item }))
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
    auth_query_name:
      authType === 'query'
        ? String(values.auth_query_name ?? '').trim()
        : null,
    extra_headers: cleanNameValues(values.extra_headers),
    extra_query: cleanNameValues(values.extra_query)
  };
};
