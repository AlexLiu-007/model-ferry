import { httpClient } from './http';

export type PortalModelModality = 'text' | 'image' | 'audio' | 'video';

export type ReasoningEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max';

export interface PortalModel {
  id: string;
  name: string;
  owned_by: string;
  description: string;
  input_modalities?: PortalModelModality[];
  output_modalities?: PortalModelModality[];
  supports_structured_output?: boolean;
  supports_tools?: boolean;
  max_context_tokens?: number | null;
  max_output_tokens?: number | null;
  thinking_enabled: boolean;
  reasoning_efforts: ReasoningEffort[];
}

export interface PortalModelListResponse {
  items: PortalModel[];
}

const MODELS_PATH = '/api/portal/v1/models';

export const listPortalModels = (): Promise<PortalModelListResponse> =>
  httpClient.request<PortalModelListResponse>(MODELS_PATH);
