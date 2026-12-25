import { httpClient } from './http';
import type { AuthConfig } from './providers';

export type ChannelStatus = 'active' | 'disabled';
export type PriorityGroup = 'primary' | 'fallback';

export interface ChannelSummary {
  id: string;
  provider_id: string;
  provider_code: string;
  provider_name: string;
  name: string;
  base_url: string;
  weight: number;
  status: ChannelStatus;
  remark: string;
  key_count: number;
  auth_config: AuthConfig;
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
  providerId?: string;
  keyword?: string;
  status?: ChannelStatus;
}

export interface CreateChannelInput {
  provider_id: string;
  name: string;
  base_url: string;
  weight?: number;
  status?: ChannelStatus;
  remark?: string;
  auth_config?: AuthConfig;
  initial_secret?: string;
}

export interface UpdateChannelInput {
  provider_id?: string;
  name?: string;
  base_url?: string;
  weight?: number;
  status?: ChannelStatus;
  remark?: string;
  auth_config?: AuthConfig;
}

export interface ChannelTestResponse {
  channel_id: string;
  status: string;
  message: string;
}

export interface ChannelKeySummary {
  id: string;
  channel_id: string;
  label: string;
  secret_last4: string;
  priority_group: PriorityGroup;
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
  priorityGroup?: PriorityGroup;
}

export interface CreateChannelKeyInput {
  label: string;
  secret: string;
  priority_group?: PriorityGroup;
  weight?: number;
  status?: ChannelStatus;
  expires_at?: string;
}

export interface UpdateChannelKeyInput {
  label?: string;
  secret?: string;
  priority_group?: PriorityGroup;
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
  providerId,
  keyword,
  status
}: ChannelListParams): Promise<ChannelListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (providerId) {
    query.set('provider_id', providerId);
  }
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
  { page, pageSize, status, priorityGroup }: ChannelKeyListParams
): Promise<ChannelKeyListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (status) {
    query.set('status', status);
  }
  if (priorityGroup) {
    query.set('priority_group', priorityGroup);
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
