import type { ChannelStatus } from './channels';
import { httpClient } from './http';
import { MODELS_PATH } from './models';

export interface RouteTargetSummary {
  id: string;
  alias_id: string;
  version_id: string;
  version: string;
  channel_id: string;
  channel_name: string;
  provider_code: string;
  channel_status: ChannelStatus;
  upstream_model: string;
  priority: number;
  weight: number;
  is_canary?: boolean;
  protocols: string[];
  normalize_targets?: Record<string, string>;
  created_at: string;
  updated_at: string;
}

export interface RouteTargetListResponse {
  items: RouteTargetSummary[];
}

export interface RouteTargetListItem {
  id: string;
  alias_id: string;
  alias_name: string;
  version_id: string;
  version: string;
  is_active_version: boolean;
  channel_id: string;
  channel_name: string;
  channel_base_url: string;
  upstream_model: string;
  protocols: string[];
  normalize_targets?: Record<string, string>;
  priority: number;
  weight: number;
  is_canary?: boolean;
  created_at: string;
  updated_at: string;
}

export interface RouteTargetGlobalListResponse {
  items: RouteTargetListItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface RouteTargetGlobalListParams {
  aliasId?: string;
  versionId?: string;
  channelId?: string;
  keyword?: string;
  page: number;
  pageSize: number;
}

export interface CreateRouteTargetInput {
  version_id?: string;
  channel_id: string;
  upstream_model: string;
  priority?: number;
  weight?: number;
  is_canary?: boolean;
  protocols?: string[];
  normalize_targets?: Record<string, string>;
}

export interface UpdateRouteTargetInput {
  channel_id?: string;
  upstream_model?: string;
  priority?: number;
  weight?: number;
  is_canary?: boolean;
  protocols?: string[];
  normalize_targets?: Record<string, string>;
}

export interface BatchRouteTargetItem {
  id?: string;
  channel_id: string;
  upstream_model: string;
  priority: number;
  weight: number;
  is_canary?: boolean;
  protocols: string[];
  normalize_targets: Record<string, string>;
}

export interface BatchReplaceRouteTargetsInput {
  version_id?: string;
  targets: BatchRouteTargetItem[];
}

export interface BatchReplaceRouteTargetsResponse {
  items: RouteTargetSummary[];
}

const targetsPath = (aliasId: string): string =>
  `${MODELS_PATH}/${encodeURIComponent(aliasId)}/targets`;

const targetPath = (aliasId: string, targetId: string): string =>
  `${targetsPath(aliasId)}/${encodeURIComponent(targetId)}`;

export const ROUTE_TARGETS_GLOBAL_PATH = '/api/admin/v1/route-targets';

export const listRouteTargets = (
  aliasId: string,
  versionId?: string
): Promise<RouteTargetListResponse> => {
  const query = versionId
    ? `?${new URLSearchParams({ version_id: versionId }).toString()}`
    : '';
  return httpClient.request<RouteTargetListResponse>(
    `${targetsPath(aliasId)}${query}`
  );
};

export const listRouteTargetsGlobal = ({
  aliasId,
  versionId,
  channelId,
  keyword,
  page,
  pageSize
}: RouteTargetGlobalListParams): Promise<RouteTargetGlobalListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (aliasId) {
    query.set('alias_id', aliasId);
  }
  if (versionId) {
    query.set('version_id', versionId);
  }
  if (channelId) {
    query.set('channel_id', channelId);
  }
  if (keyword) {
    query.set('keyword', keyword);
  }
  return httpClient.request<RouteTargetGlobalListResponse>(
    `${ROUTE_TARGETS_GLOBAL_PATH}?${query.toString()}`
  );
};

export const createRouteTarget = (
  aliasId: string,
  input: CreateRouteTargetInput
): Promise<RouteTargetSummary> =>
  httpClient.request<RouteTargetSummary>(targetsPath(aliasId), {
    method: 'POST',
    body: input
  });

export const updateRouteTarget = (
  aliasId: string,
  targetId: string,
  input: UpdateRouteTargetInput
): Promise<RouteTargetSummary> =>
  httpClient.request<RouteTargetSummary>(targetPath(aliasId, targetId), {
    method: 'PATCH',
    body: input
  });

export const deleteRouteTarget = (
  aliasId: string,
  targetId: string
): Promise<void> =>
  httpClient.request<void>(targetPath(aliasId, targetId), {
    method: 'DELETE'
  });

export const batchReplaceRouteTargets = (
  aliasId: string,
  input: BatchReplaceRouteTargetsInput
): Promise<BatchReplaceRouteTargetsResponse> =>
  httpClient.request<BatchReplaceRouteTargetsResponse>(
    `${targetsPath(aliasId)}/batch`,
    {
      method: 'PUT',
      body: input
    }
  );
