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

export const listRouteTargets = (
  aliasId: string
): Promise<RouteTargetListResponse> =>
  httpClient.request<RouteTargetListResponse>(targetsPath(aliasId));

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
