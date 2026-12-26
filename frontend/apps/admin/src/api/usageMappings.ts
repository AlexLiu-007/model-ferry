import { httpClient } from './http';

export type UsageMappingStatus = 'active' | 'disabled';

export interface UsageMappingSummary {
  id: string;
  protocol_code: string | null;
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
  protocolCode?: string;
  aliasId?: string;
  itemCode?: string;
  page: number;
  pageSize: number;
}

export interface UpsertUsageMappingInput {
  protocol_code?: string;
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
  protocol_code: string;
  label?: string;
  items: UsageMappingTemplateItem[];
}

export interface UsageMappingTemplatesResponse {
  protocols: UsageMappingTemplate[];
}

export interface ApplyTemplateInput {
  protocol_code: string;
  alias_id?: string;
}

export interface ApplyTemplateResponse {
  applied?: number;
  count?: number;
}

interface RawTemplatesResponse {
  protocols?: UsageMappingTemplate[];
  templates?: UsageMappingTemplate[];
}

export const USAGE_MAPPINGS_PATH = '/api/admin/v1/usage-mappings';

const usageMappingPath = (id: string): string =>
  `${USAGE_MAPPINGS_PATH}/${encodeURIComponent(id)}`;

export const listUsageMappings = ({
  protocolCode,
  aliasId,
  itemCode,
  page,
  pageSize
}: UsageMappingListParams): Promise<UsageMappingListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (protocolCode) {
    query.set('protocol_code', protocolCode);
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
  async (): Promise<UsageMappingTemplatesResponse> => {
    const raw = await httpClient.request<RawTemplatesResponse>(
      `${USAGE_MAPPINGS_PATH}/templates`
    );
    return {
      protocols: raw.protocols ?? raw.templates ?? []
    };
  };

export const applyUsageMappingTemplate = (
  input: ApplyTemplateInput
): Promise<ApplyTemplateResponse> =>
  httpClient.request<ApplyTemplateResponse>(
    `${USAGE_MAPPINGS_PATH}/apply-template`,
    { method: 'POST', body: input }
  );
