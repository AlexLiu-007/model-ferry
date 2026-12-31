import { httpClient } from './http';

export type ChannelStatus = 'active' | 'disabled';
export type AuthType = 'none' | 'bearer' | 'api_key_header' | 'service_account';

export interface AuthNameValue {
  name: string;
  value: string;
}

export interface AuthConfig {
  auth_type: AuthType;
  auth_header_name?: string | null;
  auth_value_prefix?: string | null;
  extra_headers: AuthNameValue[];
  service_account_email?: string | null;
  service_account_token_uri?: string | null;
  service_account_scope?: string | null;
}

export interface ChannelSummary {
  id: string;
  name: string;
  base_url: string;
  protocol_base_urls: Record<string, string>;
  weight: number;
  cost_discount_bp?: number;
  status: ChannelStatus;
  remark: string;
  key_count: number;
  auth_config?: AuthConfig;
  created_at: string;
  updated_at: string;
}

export interface ChannelListResponse {
  items: ChannelSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface ChannelListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: ChannelStatus;
}

export interface CreateChannelInput {
  name: string;
  base_url: string;
  protocol_base_urls?: Record<string, string>;
  weight?: number;
  cost_discount_bp?: number;
  status?: ChannelStatus;
  remark?: string;
  auth_config?: AuthConfig;
  initial_secret?: string;
}

export interface UpdateChannelInput {
  name?: string;
  base_url?: string;
  protocol_base_urls?: Record<string, string>;
  weight?: number;
  cost_discount_bp?: number;
  status?: ChannelStatus;
  remark?: string;
  auth_config?: AuthConfig;
}

export type ChannelTestStatus =
  | 'ok'
  | 'auth_failed'
  | 'unreachable'
  | 'no_key';

export interface ChannelTestResponse {
  channel_id: string;
  status: ChannelTestStatus;
  http_status: number | null;
  latency_ms: number;
  message: string;
}

export interface ChannelKeySummary {
  id: string;
  channel_id: string;
  label: string;
  secret_last4: string;
  weight: number;
  status: ChannelStatus;
  expires_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface ChannelKeyListResponse {
  items: ChannelKeySummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface ChannelKeyListParams {
  page: number;
  pageSize: number;
  status?: ChannelStatus;
}

export interface CreateChannelKeyInput {
  label: string;
  secret: string;
  weight?: number;
  status?: ChannelStatus;
  expires_at?: string;
}

export interface UpdateChannelKeyInput {
  label?: string;
  secret?: string;
  weight?: number;
  status?: ChannelStatus;
  expires_at?: string | null;
}

export const CHANNELS_PATH = '/api/admin/v1/channels';

const channelPath = (channelId: string): string =>
  `${CHANNELS_PATH}/${encodeURIComponent(channelId)}`;

const channelKeyPath = (channelId: string, keyId: string): string =>
  `${channelPath(channelId)}/keys/${encodeURIComponent(keyId)}`;

export const listChannels = ({
  page,
  pageSize,
  keyword,
  status
}: ChannelListParams): Promise<ChannelListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  if (status) {
    query.set('status', status);
  }
  return httpClient.request<ChannelListResponse>(
    `${CHANNELS_PATH}?${query.toString()}`
  );
};

export const getChannel = (id: string): Promise<ChannelSummary> =>
  httpClient.request<ChannelSummary>(channelPath(id));

export const createChannel = (
  input: CreateChannelInput
): Promise<ChannelSummary> =>
  httpClient.request<ChannelSummary>(CHANNELS_PATH, {
    method: 'POST',
    body: input
  });

export const updateChannelCostDiscount = (
  channelId: string,
  costDiscountBp: number
): Promise<ChannelSummary> =>
  httpClient.request<ChannelSummary>(`${channelPath(channelId)}/cost-discount`, {
    method: 'PATCH',
    body: { cost_discount_bp: costDiscountBp }
  });

export const updateChannel = (
  id: string,
  input: UpdateChannelInput
): Promise<ChannelSummary> =>
  httpClient.request<ChannelSummary>(channelPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteChannel = (id: string): Promise<void> =>
  httpClient.request<void>(channelPath(id), { method: 'DELETE' });

export const testChannel = (id: string): Promise<ChannelTestResponse> =>
  httpClient.request<ChannelTestResponse>(`${channelPath(id)}/test`, {
    method: 'POST'
  });

export const listChannelKeys = (
  channelId: string,
  { page, pageSize, status }: ChannelKeyListParams
): Promise<ChannelKeyListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (status) {
    query.set('status', status);
  }
  return httpClient.request<ChannelKeyListResponse>(
    `${channelPath(channelId)}/keys?${query.toString()}`
  );
};

export const createChannelKey = (
  channelId: string,
  input: CreateChannelKeyInput
): Promise<ChannelKeySummary> =>
  httpClient.request<ChannelKeySummary>(`${channelPath(channelId)}/keys`, {
    method: 'POST',
    body: input
  });

export const updateChannelKey = (
  channelId: string,
  keyId: string,
  input: UpdateChannelKeyInput
): Promise<ChannelKeySummary> =>
  httpClient.request<ChannelKeySummary>(channelKeyPath(channelId, keyId), {
    method: 'PATCH',
    body: input
  });

export const deleteChannelKey = (
  channelId: string,
  keyId: string
): Promise<void> =>
  httpClient.request<void>(channelKeyPath(channelId, keyId), {
    method: 'DELETE'
  });
