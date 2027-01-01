import { httpClient } from './http';

export type KeyStatus = 'active' | 'disabled';

export type KeyApprovalStatus = 'pending' | 'approved' | 'rejected';

export interface KeySummary {
  id: string;
  name: string;
  key_prefix: string;
  status: KeyStatus;
  approval_status: KeyApprovalStatus;
  reviewed_by: string | null;
  reviewed_at: string | null;
  created_by: string;
  created_by_name: string;
  created_by_role: string;
  assigned_user_id: string | null;
  assigned_user_name: string | null;
  allowed_models: string[];
  rpm_limit: number | null;
  tpm_limit: number | null;
  last_used_at: string | null;
  secret_available?: boolean;
  created_at: string;
  updated_at: string;
}

export interface KeyListResponse {
  items: KeySummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface KeyListParams {
  status?: KeyStatus;
  page?: number;
  page_size?: number;
  keyword?: string;
}

export interface CreatedKey {
  id: string;
  name: string;
  key: string;
  key_prefix: string;
  status: KeyStatus;
  approval_status: KeyApprovalStatus;
  reviewed_by: string | null;
  reviewed_at: string | null;
  tenant_id: string;
  created_by: string;
  assigned_user_id: string | null;
  allowed_models: string[];
  rpm_limit: number | null;
  tpm_limit: number | null;
  created_at: string;
}

export interface KeyDetailResponse {
  key: KeySummary;
}

export interface KeyQuota {
  key_id: string;
  monthly_token_limit: number | null;
  monthly_tokens_used: number;
  usage_percent: number | null;
  alert: boolean;
}

export interface CreateKeyInput {
  name: string;
  assigned_user_id?: string;
  allowed_models?: string[];
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

export interface UpdateKeyInput {
  name?: string;
  status?: KeyStatus;
  assigned_user_id?: string | null;
  allowed_models?: string[];
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

const KEYS_PATH = '/api/portal/v1/keys';

const toQuery = (params: Record<string, string | undefined>): string => {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value) {
      query.set(key, value);
    }
  }
  return query.toString();
};

export const listKeys = ({
  status,
  page,
  page_size,
  keyword
}: KeyListParams = {}): Promise<KeyListResponse> =>
  httpClient.request<KeyListResponse>(
    `${KEYS_PATH}?${toQuery({
      status,
      page: String(page ?? 1),
      page_size: String(page_size ?? 10),
      keyword
    })}`
  );

export const createKey = (input: CreateKeyInput): Promise<CreatedKey> =>
  httpClient.request<CreatedKey>(KEYS_PATH, {
    method: 'POST',
    body: input
  });

export const getKey = (id: string): Promise<KeyDetailResponse> =>
  httpClient.request<KeyDetailResponse>(
    `${KEYS_PATH}/${encodeURIComponent(id)}`
  );

export const getKeyQuota = (id: string): Promise<KeyQuota> =>
  httpClient.request<KeyQuota>(
    `${KEYS_PATH}/${encodeURIComponent(id)}/quota`
  );

export const setKeyQuota = (
  id: string,
  monthly_token_limit: number | null
): Promise<KeyQuota> =>
  httpClient.request<KeyQuota>(
    `${KEYS_PATH}/${encodeURIComponent(id)}/quota`,
    { method: 'PUT', body: { monthly_token_limit } }
  );

export const getKeySecret = (
  id: string
): Promise<{ id: string; key: string }> =>
  httpClient.request<{ id: string; key: string }>(
    `${KEYS_PATH}/${encodeURIComponent(id)}/secret`
  );

export const updateKey = (
  id: string,
  input: UpdateKeyInput
): Promise<KeySummary> =>
  httpClient.request<KeySummary>(`${KEYS_PATH}/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    body: input
  });

export const deleteKey = (id: string): Promise<void> =>
  httpClient.request<void>(`${KEYS_PATH}/${encodeURIComponent(id)}`, {
    method: 'DELETE'
  });

export const approveKey = (id: string): Promise<KeySummary> =>
  httpClient.request<KeySummary>(
    `${KEYS_PATH}/${encodeURIComponent(id)}/approve`,
    { method: 'POST' }
  );

export const rejectKey = (id: string): Promise<KeySummary> =>
  httpClient.request<KeySummary>(
    `${KEYS_PATH}/${encodeURIComponent(id)}/reject`,
    { method: 'POST' }
  );
