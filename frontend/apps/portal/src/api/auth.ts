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
}

export interface PortalMeTenant {
  id: string;
  name: string;
  slug: string;
  status: string;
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
}

export interface RegisterResult {
  tenant_id: string;
  user_id: string;
}

export interface RegisterTenantInput {
  name: string;
  slug?: string;
  contact_email?: string;
  contact_phone?: string;
  email: string;
  display_name: string;
  password: string;
}

export interface RegisterMemberInput {
  token: string;
  email: string;
  display_name: string;
  password: string;
}

const AUTH_PATH = '/api/portal/v1/auth';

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

export const getMeRequest = (): Promise<PortalMeResponse> =>
  httpClient.request<PortalMeResponse>(`${AUTH_PATH}/me`);

export const logoutRequest = (): Promise<void> =>
  httpClient.request<void>(`${AUTH_PATH}/logout`, { method: 'POST' });

export const getRegistrationInfoRequest = (
  token: string
): Promise<RegistrationInfo> =>
  httpClient.request<RegistrationInfo>(
    `${AUTH_PATH}/registration-info?token=${encodeURIComponent(token)}`
  );

export const registerTenantRequest = async (
  input: RegisterTenantInput
): Promise<RegisterResult> => {
  const credential = await encryptCredential(
    { password: input.password },
    'tenant_register'
  );
  const body: Record<string, string | typeof credential> = {
    name: input.name,
    email: input.email,
    display_name: input.display_name,
    credential
  };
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
      credential
    }
  });
};
