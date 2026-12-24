import { httpClient } from './http';

export type GroupStatus = 'active' | 'disabled';

export interface GroupSummary {
  id: string;
  name: string;
  multiplier_bp: number;
  description: string;
  status: GroupStatus;
  created_at: string;
  updated_at: string;
}

export interface GroupListResponse {
  items: GroupSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface GroupListParams {
  page: number;
  pageSize: number;
  keyword?: string;
  status?: GroupStatus;
}

export interface CreateGroupInput {
  name: string;
  multiplier_bp: number;
  description?: string;
  status?: GroupStatus;
}

export interface UpdateGroupInput {
  name?: string;
  multiplier_bp?: number;
  description?: string;
  status?: GroupStatus;
}

export const GROUPS_PATH = '/api/admin/v1/groups';

const groupPath = (id: string): string =>
  `${GROUPS_PATH}/${encodeURIComponent(id)}`;

export const listGroups = ({
  page,
  pageSize,
  keyword,
  status
}: GroupListParams): Promise<GroupListResponse> => {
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
  return httpClient.request<GroupListResponse>(
    `${GROUPS_PATH}?${query.toString()}`
  );
};

export const getGroup = (id: string): Promise<GroupSummary> =>
  httpClient.request<GroupSummary>(groupPath(id));

export const createGroup = (input: CreateGroupInput): Promise<GroupSummary> =>
  httpClient.request<GroupSummary>(GROUPS_PATH, {
    method: 'POST',
    body: input
  });

export const updateGroup = (
  id: string,
  input: UpdateGroupInput
): Promise<GroupSummary> =>
  httpClient.request<GroupSummary>(groupPath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteGroup = (id: string): Promise<void> =>
  httpClient.request<void>(groupPath(id), { method: 'DELETE' });
