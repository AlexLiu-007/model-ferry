import { httpClient } from './http';

export interface PortalModel {
  id: string;
  name: string;
  owned_by: string;
  description: string;
}

export interface PortalModelListResponse {
  items: PortalModel[];
}

const MODELS_PATH = '/api/portal/v1/models';

export const listPortalModels = (): Promise<PortalModelListResponse> =>
  httpClient.request<PortalModelListResponse>(MODELS_PATH);
