import { httpClient } from './http';
import { buildQuery } from './query';

export interface AuditLogItem {
  id: string;
  actor_type: string | null;
  actor_id: string | null;
  actor_name: string | null;
  action: string;
  target_type: string | null;
  target_id: string | null;
  detail: unknown;
  request_id: string | null;
  ip_address: string | null;
  created_at: string;
}

export interface AuditLogListResponse {
  items: AuditLogItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface AuditLogListParams {
  action?: string;
  target_type?: string;
  target_id?: string;
  actor_type?: string;
  from?: string;
  to?: string;
  page: number;
  pageSize: number;
}

export const AUDIT_LOGS_PATH = '/api/admin/v1/audit-logs';

export const getAuditLogs = ({
  action,
  target_type,
  target_id,
  actor_type,
  from,
  to,
  page,
  pageSize
}: AuditLogListParams): Promise<AuditLogListResponse> => {
  const query = buildQuery([
    ['page', page],
    ['page_size', pageSize],
    ['action', action?.trim()],
    ['target_type', target_type?.trim()],
    ['target_id', target_id?.trim()],
    ['actor_type', actor_type],
    ['from', from],
    ['to', to]
  ]);
  return httpClient.request<AuditLogListResponse>(
    `${AUDIT_LOGS_PATH}${query}`
  );
};
