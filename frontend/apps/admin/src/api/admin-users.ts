import { httpClient } from './http';

export type AdminRole = 'admin' | 'super_admin';
export type AdminStatus = 'active' | 'disabled';

export interface AdminUserRecord {
  id: string;
  username: string;
  email: string;
  display_name: string | null;
  role: AdminRole;
  status: AdminStatus;
  created_at: string;
  updated_at: string;
}

export interface AdminUserListResponse {
  items: AdminUserRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface AdminUserListParams {
  page: number;
  pageSize: number;
  keyword: string;
}

export interface CreateAdminUserInput {
  username: string;
  email: string;
  display_name: string;
  password: string;
  role: AdminRole;
}

export interface UpdateAdminUserInput {
  display_name?: string;
  email?: string;
  role?: AdminRole;
  status?: AdminStatus;
}

export const ADMIN_USERS_PATH = '/api/admin/v1/admin-users';

export const listAdminUsersRequest = ({
  page,
  pageSize,
  keyword
}: AdminUserListParams): Promise<AdminUserListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (keyword) {
    query.set('keyword', keyword);
  }
  return httpClient.request<AdminUserListResponse>(
    `${ADMIN_USERS_PATH}?${query.toString()}`
  );
};

export const createAdminUserRequest = (
  input: CreateAdminUserInput
): Promise<AdminUserRecord> =>
  httpClient.request<AdminUserRecord>(ADMIN_USERS_PATH, {
    method: 'POST',
    body: input
  });

export const updateAdminUserRequest = (
  id: string,
  input: UpdateAdminUserInput
): Promise<AdminUserRecord> =>
  httpClient.request<AdminUserRecord>(
    `${ADMIN_USERS_PATH}/${encodeURIComponent(id)}`,
    {
      method: 'PATCH',
      body: input
    }
  );

export const resetAdminUserPasswordRequest = (
  id: string,
  newPassword: string
): Promise<void> =>
  httpClient.request<void>(
    `${ADMIN_USERS_PATH}/${encodeURIComponent(id)}/reset-password`,
    {
      method: 'POST',
      body: { new_password: newPassword }
    }
  );
