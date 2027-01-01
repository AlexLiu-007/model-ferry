import { httpClient } from './http';
import type { DisabledReason } from './tenants';

export type UserStatus = 'active' | 'disabled';
export type UserRole = 'owner' | 'member';
export type RegisteredVia = 'admin_created' | 'portal_signup' | 'member_invite';

export interface UserRecord {
  id: string;
  tenant_id: string;
  tenant_name: string;
  email: string;
  display_name: string;
  role: UserRole;
  registered_via: RegisteredVia;
  status: UserStatus;
  disabled_reason: DisabledReason | null;
  registered_at: string;
  last_login_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface UpdateUserInput {
  status: UserStatus;
}

export const USERS_PATH = '/api/admin/v1/users';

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

export const resetTenantUserPasswordRequest = (id: string): Promise<void> =>
  httpClient.request<void>(
    `${USERS_PATH}/${encodeURIComponent(id)}/reset-password`,
    { method: 'POST' }
  );
