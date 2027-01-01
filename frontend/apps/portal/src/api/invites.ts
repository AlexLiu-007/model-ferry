import { httpClient } from './http';

export type MemberRole = 'owner' | 'member';
export type MemberStatus = 'active' | 'disabled';
export type DisabledReason = 'manual' | 'tenant_disabled';

export interface TenantMemberRecord {
  id: string;
  email: string;
  display_name: string;
  role: MemberRole;
  status: MemberStatus;
  disabled_reason: DisabledReason | null;
  registered_at: string;
  last_login_at: string | null;
}

export interface TenantMemberListResponse {
  items: TenantMemberRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface TenantMemberListParams {
  page: number;
  pageSize: number;
  keyword?: string;
}

export type InviteStatus = 'pending' | 'accepted' | 'revoked' | 'expired';

export interface InviteRecord {
  id: string;
  email: string;
  status: InviteStatus;
  expires_at: string;
  accepted_by: string | null;
  accepted_at: string | null;
  created_at: string;
}

export interface InviteListResponse {
  items: InviteRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface InviteListParams {
  page: number;
  pageSize: number;
  status?: InviteStatus;
}

export interface CreatedInvite {
  id: string;
  email: string;
  token: string;
  url: string;
  expires_at: string;
}

export interface CreateInviteInput {
  email: string;
  expires_in_seconds?: number;
}

const TENANT_PATH = '/api/portal/v1/tenant';

const toQuery = (params: Record<string, string | undefined>): string => {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value) {
      query.set(key, value);
    }
  }
  return query.toString();
};

export const listMembersRequest = ({
  page,
  pageSize,
  keyword
}: TenantMemberListParams): Promise<TenantMemberListResponse> =>
  httpClient.request<TenantMemberListResponse>(
    `${TENANT_PATH}/members?${toQuery({
      page: String(page),
      page_size: String(pageSize),
      keyword
    })}`
  );

export const createInviteRequest = (
  input: CreateInviteInput
): Promise<CreatedInvite> =>
  httpClient.request<CreatedInvite>(`${TENANT_PATH}/member-invites`, {
    method: 'POST',
    body: input
  });

export const listInvitesRequest = ({
  page,
  pageSize,
  status
}: InviteListParams): Promise<InviteListResponse> =>
  httpClient.request<InviteListResponse>(
    `${TENANT_PATH}/member-invites?${toQuery({
      page: String(page),
      page_size: String(pageSize),
      status
    })}`
  );

export const revokeInviteRequest = (id: string): Promise<void> =>
  httpClient.request<void>(
    `${TENANT_PATH}/member-invites/${encodeURIComponent(id)}`,
    { method: 'DELETE' }
  );

export const removeTenantMember = (memberId: string): Promise<void> =>
  httpClient.request<void>(
    `${TENANT_PATH}/members/${encodeURIComponent(memberId)}`,
    { method: 'DELETE' }
  );

export const resetMemberPasswordRequest = (memberId: string): Promise<void> =>
  httpClient.request<void>(
    `${TENANT_PATH}/members/${encodeURIComponent(memberId)}/reset-password`,
    { method: 'POST' }
  );
