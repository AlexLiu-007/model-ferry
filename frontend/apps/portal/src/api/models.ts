import { httpClient } from './http';

export type PortalModelModality = 'text' | 'image' | 'audio' | 'video';

export type ReasoningEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max';

export interface PortalPricingLevel {
  key: string;
  when: Record<string, unknown>;
}

export interface PortalPricingItem {
  item_code: string;
  name: string;
  unit: string;
  per_units: number;
  prices: Record<string, number>;
}

export interface PortalPricingSchedule {
  name: string;
  description: string;
  timezone: string;
  rules: unknown;
}

export interface PortalModelPricing {
  currency: string;
  default_level: string;
  input_per_million_micro: number | null;
  output_per_million_micro: number | null;
  starting?: boolean;
  levels: PortalPricingLevel[];
  items: PortalPricingItem[];
  schedule?: PortalPricingSchedule | null;
}

export interface PortalModel {
  id: string;
  name: string;
  owned_by: string;
  provider_id: string;
  provider_name: string;
  protocols: string[];
  description: string;
  input_modalities?: PortalModelModality[];
  output_modalities?: PortalModelModality[];
  supports_structured_output?: boolean;
  supports_tools?: boolean;
  max_context_tokens?: number | null;
  max_output_tokens?: number | null;
  thinking_enabled: boolean;
  reasoning_efforts: ReasoningEffort[];
  pricing?: PortalModelPricing | null;
}

export interface PortalModelListResponse {
  items: PortalModel[];
}

export interface ListPortalModelsParams {
  provider_id?: string;
}

const MODELS_PATH = '/api/portal/v1/models';

export const listPortalModels = (
  params: ListPortalModelsParams = {}
): Promise<PortalModelListResponse> => {
  const search = new URLSearchParams();
  if (params.provider_id) {
    search.set('provider_id', params.provider_id);
  }
  const query = search.toString();
  return httpClient.request<PortalModelListResponse>(
    query ? `${MODELS_PATH}?${query}` : MODELS_PATH
  );
};
