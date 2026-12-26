import { httpClient } from './http';
import { MODELS_PATH } from './models';

export type ModelVersionStatus = 'active' | 'inactive';

export interface ModelVersionPriceSummary {
  has_price: boolean;
  currency: string | null;
  item_count: number;
}

export interface ModelVersionSummary {
  id: string;
  alias_id: string;
  version: string;
  description: string;
  status: ModelVersionStatus;
  activated_at: string | null;
  route_count: number;
  price_summary?: ModelVersionPriceSummary | null;
  created_at: string;
  updated_at: string;
}

export interface ModelVersionListResponse {
  items: ModelVersionSummary[];
}

export interface CreateModelVersionInput {
  version: string;
  description?: string;
  copy_from_version_id?: string | null;
}

export interface UpdateModelVersionInput {
  version?: string;
  description?: string;
}

const versionsPath = (aliasId: string): string =>
  `${MODELS_PATH}/${encodeURIComponent(aliasId)}/versions`;

const versionPath = (aliasId: string, versionId: string): string =>
  `${versionsPath(aliasId)}/${encodeURIComponent(versionId)}`;

export const listModelVersions = (
  aliasId: string
): Promise<ModelVersionListResponse> =>
  httpClient.request<ModelVersionListResponse>(versionsPath(aliasId));

export const createModelVersion = (
  aliasId: string,
  input: CreateModelVersionInput
): Promise<ModelVersionSummary> =>
  httpClient.request<ModelVersionSummary>(versionsPath(aliasId), {
    method: 'POST',
    body: input
  });

export const activateModelVersion = (
  aliasId: string,
  versionId: string
): Promise<ModelVersionSummary> =>
  httpClient.request<ModelVersionSummary>(
    `${versionPath(aliasId, versionId)}/activate`,
    { method: 'POST' }
  );

export const updateModelVersion = (
  aliasId: string,
  versionId: string,
  input: UpdateModelVersionInput
): Promise<ModelVersionSummary> =>
  httpClient.request<ModelVersionSummary>(versionPath(aliasId, versionId), {
    method: 'PATCH',
    body: input
  });

export const deleteModelVersion = (
  aliasId: string,
  versionId: string
): Promise<void> =>
  httpClient.request<void>(versionPath(aliasId, versionId), {
    method: 'DELETE'
  });

export const formatVersionPriceSummary = (
  summary: ModelVersionPriceSummary | null | undefined
): string => {
  if (!summary || !summary.has_price) {
    return '无价格';
  }
  const currency = summary.currency ?? '—';
  return `${currency} · ${summary.item_count} 项`;
};
