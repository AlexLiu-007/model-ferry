import { httpClient } from './http';

export type UsageMappingStatus = 'active' | 'disabled';

export interface UsageMappingSummary {
  id: string;
  provider_id: string | null;
  provider_code?: string | null;
  provider_name?: string | null;
  alias_id: string | null;
  alias_name?: string | null;
  item_code: string;
  config: unknown;
  status: UsageMappingStatus;
  updated_at: string;
}

export interface UsageMappingListResponse {
  items: UsageMappingSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface UsageMappingListParams {
  providerId?: string;
  aliasId?: string;
  itemCode?: string;
  page: number;
  pageSize: number;
}

export interface UpsertUsageMappingInput {
  provider_id?: string;
  alias_id?: string;
  item_code: string;
  config: unknown;
  status?: UsageMappingStatus;
}

export interface UpdateUsageMappingInput {
  config?: unknown;
  status?: UsageMappingStatus;
}

export interface UsageMappingTemplateItem {
  item_code: string;
  config: unknown;
}

export interface UsageMappingTemplate {
  provider_code: string;
  provider_name?: string;
  items: UsageMappingTemplateItem[];
}

export interface UsageMappingTemplatesResponse {
  templates: UsageMappingTemplate[];
}

export interface ApplyTemplateInput {
  provider_id?: string;
  alias_id?: string;
  provider_code: string;
}

export interface ApplyTemplateResponse {
  applied?: number;
  count?: number;
}

export const USAGE_MAPPINGS_PATH = '/api/admin/v1/usage-mappings';

const usageMappingPath = (id: string): string =>
  `${USAGE_MAPPINGS_PATH}/${encodeURIComponent(id)}`;

export const listUsageMappings = ({
  providerId,
  aliasId,
  itemCode,
  page,
  pageSize
}: UsageMappingListParams): Promise<UsageMappingListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (providerId) {
    query.set('provider_id', providerId);
  }
  if (aliasId) {
    query.set('alias_id', aliasId);
  }
  if (itemCode) {
    query.set('item_code', itemCode);
  }
  return httpClient.request<UsageMappingListResponse>(
    `${USAGE_MAPPINGS_PATH}?${query.toString()}`
  );
};

export const upsertUsageMapping = (
  input: UpsertUsageMappingInput
): Promise<UsageMappingSummary> =>
  httpClient.request<UsageMappingSummary>(USAGE_MAPPINGS_PATH, {
    method: 'POST',
    body: input
  });

export const updateUsageMapping = (
  id: string,
  input: UpdateUsageMappingInput
): Promise<UsageMappingSummary> =>
  httpClient.request<UsageMappingSummary>(usageMappingPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteUsageMapping = (id: string): Promise<void> =>
  httpClient.request<void>(usageMappingPath(id), { method: 'DELETE' });

export const getUsageMappingTemplates =
  (): Promise<UsageMappingTemplatesResponse> =>
    httpClient.request<UsageMappingTemplatesResponse>(
      `${USAGE_MAPPINGS_PATH}/templates`
    );

export const applyUsageMappingTemplate = (
  input: ApplyTemplateInput
): Promise<ApplyTemplateResponse> =>
  httpClient.request<ApplyTemplateResponse>(
    `${USAGE_MAPPINGS_PATH}/apply-template`,
    { method: 'POST', body: input }
  );
