import type { PasswordExpiryInfo } from '@model-ferry/shared-ui';
import { encryptCredential, type CredentialEnvelope } from './credentialCrypto';
import { httpClient } from './http';

export interface AdminUser {
  id: string;
  username: string;
  email: string;
  display_name: string | null;
  role: string;
  permissions?: string[];
  status?: string;
  created_at?: string;
  updated_at?: string;
  password_expiry?: PasswordExpiryInfo | null;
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

interface LoginRequestBody {
  identifier: string;
  credential: CredentialEnvelope;
}

export interface ChangePasswordInput {
  current_password: string;
  new_password: string;
}

const AUTH_PATH = '/api/admin/v1/auth';

export const loginRequest = async (input: LoginInput): Promise<LoginResult> => {
  const credential = await encryptCredential(
    { password: input.password },
    'login'
  );
  const body: LoginRequestBody = {
    identifier: input.identifier,
    credential
  };
  return httpClient.request<LoginResult>(`${AUTH_PATH}/login`, {
    method: 'POST',
    body
  });
};

export const getCurrentUserRequest = (): Promise<AdminUser> =>
  httpClient.request<AdminUser>(`${AUTH_PATH}/me`);

export const logoutRequest = (): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/logout`, {
    method: 'POST'
  });

export interface AdminSessionItem {
  id: string;
  created_at: string | null;
  expires_at: string | null;
  is_current: boolean;
}

export const listSessionsRequest = (): Promise<{ items: AdminSessionItem[] }> =>
  httpClient.request<{ items: AdminSessionItem[] }>(`${AUTH_PATH}/sessions`);

export const revokeSessionRequest = (id: string): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/sessions/${id}`, {
    method: 'DELETE'
  });

export const revokeOtherSessionsRequest = (): Promise<{ revoked: number }> =>
  httpClient.request<{ revoked: number }>(`${AUTH_PATH}/sessions`, {
    method: 'DELETE'
  });

export const changePasswordRequest = async (
  input: ChangePasswordInput
): Promise<void> => {
  const credential = await encryptCredential(
    {
      current_password: input.current_password,
      new_password: input.new_password
    },
    'change_password'
  );
  return httpClient.request<void>(`${AUTH_PATH}/change-password`, {
    method: 'POST',
    body: { credential }
  });
};
