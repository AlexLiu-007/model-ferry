import { httpClient } from './http';

export type ModelAliasStatus = 'active' | 'disabled';

export type ModelModality = 'text' | 'image' | 'audio' | 'video';

export type ReasoningEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max';

export type EntryProtocol =
  | 'openai_chat'
  | 'openai_responses'
  | 'anthropic_messages'
  | 'gemini_generate_content';

export interface ModelCapabilityFields {
  input_modalities: ModelModality[];
  output_modalities: ModelModality[];
  supports_structured_output: boolean;
  supports_tools: boolean;
  max_context_tokens: number | null;
  max_output_tokens: number | null;
  thinking_enabled: boolean;
  reasoning_efforts: ReasoningEffort[];
  entry_protocols: EntryProtocol[];
}

export interface ModelAliasSummary extends ModelCapabilityFields {
  id: string;
  name: string;
  provider_id: string | null;
  provider_name: string | null;
  owned_by: string;
  description: string;
  status: ModelAliasStatus;
  discount_bp?: number;
  target_count: number;
  is_listed: boolean;
  active_version_id: string | null;
  active_version: string | null;
  version_count: number;
  created_at: string;
  updated_at: string;
}

export interface ModelAliasListResponse {
  items: ModelAliasSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface ModelAliasListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: ModelAliasStatus;
}

export interface CreateModelAliasInput extends Partial<ModelCapabilityFields> {
  name: string;
  provider_id: string;
  description?: string;
  status?: ModelAliasStatus;
  discount_bp?: number;
}

export interface UpdateModelAliasInput extends Partial<ModelCapabilityFields> {
  provider_id?: string;
  description?: string;
  status?: ModelAliasStatus;
  discount_bp?: number;
}

export const MODELS_PATH = '/api/admin/v1/models';

const modelPath = (id: string): string =>
  `${MODELS_PATH}/${encodeURIComponent(id)}`;

export const listModelAliases = ({
  page,
  pageSize,
  keyword,
  status
}: ModelAliasListParams): Promise<ModelAliasListResponse> => {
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
  return httpClient.request<ModelAliasListResponse>(
    `${MODELS_PATH}?${query.toString()}`
  );
};

export const getModelAlias = (id: string): Promise<ModelAliasSummary> =>
  httpClient.request<ModelAliasSummary>(modelPath(id));

export const createModelAlias = (
  input: CreateModelAliasInput
): Promise<ModelAliasSummary> =>
  httpClient.request<ModelAliasSummary>(MODELS_PATH, {
    method: 'POST',
    body: input
  });

export const updateModelAlias = (
  id: string,
  input: UpdateModelAliasInput
): Promise<ModelAliasSummary> =>
  httpClient.request<ModelAliasSummary>(modelPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteModelAlias = (id: string): Promise<void> =>
  httpClient.request<void>(modelPath(id), { method: 'DELETE' });
