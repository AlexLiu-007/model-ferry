import type { ChannelStatus } from './channels';
import { httpClient } from './http';
import { MODELS_PATH } from './models';

export type RouteTargetTransform = 'passthrough' | 'canonical';

export interface RouteTargetSummary {
  id: string;
  alias_id: string;
  channel_id: string;
  channel_name: string;
  provider_code: string;
  channel_status: ChannelStatus;
  upstream_model: string;
  priority: number;
  weight: number;
  transform: RouteTargetTransform;
  capabilities: string[];
  protocols: string[];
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
  channel_id: string;
  channel_name: string;
  channel_base_url: string;
  upstream_model: string;
  protocols: string[];
  transform: RouteTargetTransform;
  priority: number;
  weight: number;
  capabilities: string[];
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
  channelId?: string;
  keyword?: string;
  page: number;
  pageSize: number;
}

export interface CreateRouteTargetInput {
  channel_id: string;
  upstream_model: string;
  priority?: number;
  weight?: number;
  transform?: RouteTargetTransform;
  capabilities?: string[];
  protocols?: string[];
}

export interface UpdateRouteTargetInput {
  channel_id?: string;
  upstream_model?: string;
  priority?: number;
  weight?: number;
  transform?: RouteTargetTransform;
  capabilities?: string[];
  protocols?: string[];
}

const targetsPath = (aliasId: string): string =>
  `${MODELS_PATH}/${encodeURIComponent(aliasId)}/targets`;

const targetPath = (aliasId: string, targetId: string): string =>
  `${targetsPath(aliasId)}/${encodeURIComponent(targetId)}`;

export const ROUTE_TARGETS_GLOBAL_PATH = '/api/admin/v1/route-targets';

export const listRouteTargets = (
  aliasId: string
): Promise<RouteTargetListResponse> =>
  httpClient.request<RouteTargetListResponse>(targetsPath(aliasId));

export const listRouteTargetsGlobal = ({
  aliasId,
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
