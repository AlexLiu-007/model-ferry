import type { PasswordExpiryInfo } from '@model-ferry/shared-ui';
import { encryptCredential } from './credentialCrypto';
import { httpClient } from './http';

export type PortalRole = 'owner' | 'member';

export interface PortalLoginUser {
  id: string;
  email: string;
  display_name: string;
  role: PortalRole;
  tenant_id: string;
  tenant_name: string;
  password_expiry?: PasswordExpiryInfo | null;
  permissions?: string[];
}

export interface PortalLoginResult {
  token: string;
  expires_at: string;
  user: PortalLoginUser;
}

export interface PortalMeUser {
  id: string;
  email: string;
  display_name: string;
  role: PortalRole;
  tenant_id: string;
  password_expiry?: PasswordExpiryInfo | null;
  permissions?: string[];
}

export interface PortalMeTenant {
  id: string;
  name: string;
  slug: string;
  status: string;
  contact_email: string | null;
  contact_phone: string | null;
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

export interface PortalMeResponse {
  user: PortalMeUser;
  tenant: PortalMeTenant;
}

export interface RegistrationInfo {
  type: 'member_invite';
  tenant_name: string;
  email: string;
  expires_at: string;
  registration_enabled?: boolean;
}

export interface PortalPublicConfig {
  platform_name: string;
  registration_enabled: boolean;
  invite_enabled: boolean;
  recharge_account_name: string;
  recharge_bank_name: string;
  recharge_account_number: string;
  recharge_instructions: string;
}

export interface RegisterResult {
  tenant_id: string;
  user_id: string;
}

export interface RegisterTenantInput {
  name?: string;
  slug?: string;
  contact_email?: string;
  contact_phone?: string;
  email: string;
  display_name: string;
  email_code: string;
  password: string;
}

export interface RegisterMemberInput {
  token: string;
  email: string;
  display_name: string;
  email_code: string;
  password: string;
}

export interface SendEmailCodeResult {
  expires_in: number;
  dev_code?: string;
}

export type SendEmailCodeInput =
  | { purpose: 'tenant_register'; email: string }
  | { purpose: 'member_register'; token: string }
  | { purpose: 'portal_login'; email: string };

export interface UpdateTenantProfileInput {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
}

export interface ChangePasswordInput {
  current_password: string;
  new_password: string;
}

const AUTH_PATH = '/api/portal/v1/auth';

export interface PortalSessionItem {
  id: string;
  created_at: string | null;
  expires_at: string | null;
  is_current: boolean;
}

export const listSessionsRequest = (): Promise<{ items: PortalSessionItem[] }> =>
  httpClient.request<{ items: PortalSessionItem[] }>(`${AUTH_PATH}/sessions`);

export const revokeSessionRequest = (id: string): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/sessions/${id}`, {
    method: 'DELETE'
  });

export const revokeOtherSessionsRequest = (): Promise<{ revoked: number }> =>
  httpClient.request<{ revoked: number }>(`${AUTH_PATH}/sessions`, {
    method: 'DELETE'
  });

export const loginRequest = async (
  email: string,
  password: string
): Promise<PortalLoginResult> => {
  const credential = await encryptCredential({ password }, 'portal_login');
  return httpClient.request<PortalLoginResult>(`${AUTH_PATH}/login`, {
    method: 'POST',
    body: { email, credential }
  });
};

export const loginWithEmailCodeRequest = (
  email: string,
  emailCode: string
): Promise<PortalLoginResult> =>
  httpClient.request<PortalLoginResult>(`${AUTH_PATH}/login/email-code`, {
    method: 'POST',
    body: { email, email_code: emailCode }
  });

export const getMeRequest = (): Promise<PortalMeResponse> =>
  httpClient.request<PortalMeResponse>(`${AUTH_PATH}/me`);

export const logoutRequest = (): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/logout`, { method: 'POST' });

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

export const getPublicConfigRequest = (): Promise<PortalPublicConfig> =>
  httpClient.request<PortalPublicConfig>(`${AUTH_PATH}/public-config`);

export const getRegistrationInfoRequest = (
  token: string
): Promise<RegistrationInfo> =>
  httpClient.request<RegistrationInfo>(
    `${AUTH_PATH}/registration-info?token=${encodeURIComponent(token)}`
  );

export const sendEmailCodeRequest = (
  input: SendEmailCodeInput
): Promise<SendEmailCodeResult> =>
  httpClient.request<SendEmailCodeResult>(
    `${AUTH_PATH}/email-verification/send`,
    { method: 'POST', body: input }
  );

export const registerTenantRequest = async (
  input: RegisterTenantInput
): Promise<RegisterResult> => {
  const credential = await encryptCredential(
    { password: input.password },
    'tenant_register'
  );
  const body: Record<string, string | typeof credential> = {
    email: input.email,
    display_name: input.display_name,
    email_code: input.email_code,
    credential
  };
  if (input.name) {
    body.name = input.name;
  }
  if (input.slug) {
    body.slug = input.slug;
  }
  if (input.contact_email) {
    body.contact_email = input.contact_email;
  }
  if (input.contact_phone) {
    body.contact_phone = input.contact_phone;
  }
  return httpClient.request<RegisterResult>(`${AUTH_PATH}/register/tenant`, {
    method: 'POST',
    body
  });
};

export const registerMemberRequest = async (
  input: RegisterMemberInput
): Promise<RegisterResult> => {
  const credential = await encryptCredential(
    { password: input.password },
    'member_register'
  );
  return httpClient.request<RegisterResult>(`${AUTH_PATH}/register/member`, {
    method: 'POST',
    body: {
      token: input.token,
      email: input.email,
      display_name: input.display_name,
      email_code: input.email_code,
      credential
    }
  });
};

export const updateTenantProfileRequest = (
  input: UpdateTenantProfileInput
): Promise<PortalMeTenant> => {
  const body: Record<string, string> = {
    name: input.name,
    slug: input.slug
  };
  if (input.contact_email) {
    body.contact_email = input.contact_email;
  }
  if (input.contact_phone) {
    body.contact_phone = input.contact_phone;
  }
  return httpClient.request<PortalMeTenant>('/api/portal/v1/tenant/profile', {
    method: 'PUT',
    body
  });
};
