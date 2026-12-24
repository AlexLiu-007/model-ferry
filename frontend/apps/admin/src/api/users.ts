import { httpClient } from './http';

export type UserStatus = 'active' | 'disabled';

export interface UserRecord {
  id: string;
  tenant_id: string;
  tenant_name: string;
  email: string;
  display_name: string;
  status: UserStatus;
  created_at: string;
  updated_at: string;
}

export interface UserListResponse {
  items: UserRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface UserListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  tenantId?: string;
  status?: UserStatus;
}

export interface CreateUserInput {
  tenant_id: string;
  email: string;
  display_name: string;
}

export interface UpdateUserInput {
  email?: string;
  display_name?: string;
  status?: UserStatus;
}

export const USERS_PATH = '/api/admin/v1/users';

export const listUsersRequest = ({
  page,
  pageSize,
  keyword,
  tenantId,
  status
}: UserListParams): Promise<UserListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  if (tenantId) {
    query.set('tenant_id', tenantId);
  }
  if (status) {
    query.set('status', status);
  }
  return httpClient.request<UserListResponse>(
    `${USERS_PATH}?${query.toString()}`
  );
};

export const createUserRequest = (
  input: CreateUserInput
): Promise<UserRecord> =>
  httpClient.request<UserRecord>(USERS_PATH, {
    method: 'POST',
    body: input
  });

export const updateUserRequest = (
  id: string,
  input: UpdateUserInput
): Promise<UserRecord> =>
  httpClient.request<UserRecord>(
    `${USERS_PATH}/${encodeURIComponent(id)}`,
    {
      method: 'PATCH',
      body: input
    }
  );

export const deleteUserRequest = (id: string): Promise<void> =>
  httpClient.request<void>(`${USERS_PATH}/${encodeURIComponent(id)}`, {
    method: 'DELETE'
  });
