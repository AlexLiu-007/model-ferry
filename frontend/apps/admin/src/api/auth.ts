import { httpClient } from './http';

export interface AdminUser {
  id: string;
  username: string;
  email: string;
  display_name: string | null;
  role: string;
  status?: string;
  created_at?: string;
  updated_at?: string;
}

export interface LoginResult {
  access_token: string;
  token_type: string;
  expires_in: number;
  user: AdminUser;
}

interface LoginInput {
  identifier: string;
  password: string;
}

export interface ChangePasswordInput {
  current_password: string;
  new_password: string;
}

const AUTH_PATH = '/api/admin/v1/auth';

export const loginRequest = (input: LoginInput): Promise<LoginResult> =>
  httpClient.request<LoginResult>(`${AUTH_PATH}/login`, {
    method: 'POST',
    body: input
  });

export const getCurrentUserRequest = (): Promise<AdminUser> =>
  httpClient.request<AdminUser>(`${AUTH_PATH}/me`);

export const logoutRequest = (): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/logout`, {
    method: 'POST'
  });

export const changePasswordRequest = (
  input: ChangePasswordInput
): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/change-password`, {
    method: 'POST',
    body: input
  });
