import { httpClient } from './http';

export type ProviderStatus = 'active' | 'disabled';
export type AuthType = 'none' | 'bearer' | 'api_key_header' | 'query';

export interface AuthNameValue {
  name: string;
  value: string;
}

export interface AuthConfig {
  auth_type: AuthType;
  auth_header_name?: string | null;
  auth_value_prefix?: string | null;
  auth_query_name?: string | null;
  extra_headers: AuthNameValue[];
  extra_query: AuthNameValue[];
}

export interface ProviderSummary {
  id: string;
  code: string;
  name: string;
  status: ProviderStatus;
  remark: string;
  channel_count: number;
  auth_config: AuthConfig;
  created_at: string;
  updated_at: string;
}

export interface ProviderListResponse {
  items: ProviderSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface ProviderListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: ProviderStatus;
}

export interface CreateProviderInput {
  code: string;
  name: string;
  status?: ProviderStatus;
  remark?: string;
  auth_config?: AuthConfig;
}

export interface UpdateProviderInput {
  name?: string;
  status?: ProviderStatus;
  remark?: string;
  auth_config?: AuthConfig;
}

export const PROVIDERS_PATH = '/api/admin/v1/providers';

export const listProviders = ({
  page,
  pageSize,
  keyword,
  status
}: ProviderListParams): Promise<ProviderListResponse> => {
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
  return httpClient.request<ProviderListResponse>(
    `${PROVIDERS_PATH}?${query.toString()}`
  );
};

export const getProvider = (id: string): Promise<ProviderSummary> =>
  httpClient.request<ProviderSummary>(
    `${PROVIDERS_PATH}/${encodeURIComponent(id)}`
  );

export const createProvider = (
  input: CreateProviderInput
): Promise<ProviderSummary> =>
  httpClient.request<ProviderSummary>(PROVIDERS_PATH, {
    method: 'POST',
    body: input
  });

export const updateProvider = (
  id: string,
  input: UpdateProviderInput
): Promise<ProviderSummary> =>
  httpClient.request<ProviderSummary>(
    `${PROVIDERS_PATH}/${encodeURIComponent(id)}`,
    {
      method: 'PATCH',
      body: input
    }
  );

export const deleteProvider = (id: string): Promise<void> =>
  httpClient.request<void>(`${PROVIDERS_PATH}/${encodeURIComponent(id)}`, {
    method: 'DELETE'
  });
