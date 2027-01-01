import { httpClient } from './http';

export interface SystemHealthDatabase {
  up: boolean;
  max_connections?: number;
  total_connections?: number;
  states?: Array<{ state: string; count: number }>;
  pool: { size: number; idle: number };
}

export interface SystemHealthRedis {
  up: boolean;
  keys: number;
  used_memory_bytes: number;
  alert_threshold: number;
  capacity_exceeded: boolean;
}

export interface SystemHealthWorker {
  available: boolean;
  healthy: boolean;
  heartbeat_age_secs?: number | null;
  last_persist_age_secs?: number | null;
  fx_last_success_age_secs?: number | null;
  reconcile_last_success_age_secs?: number | null;
  stream_lag?: number | null;
  stream_pending?: number | null;
  dlq_length?: number | null;
  redis_up?: number | null;
  db_up?: number | null;
}

export interface SystemHealthResponse {
  status: 'ok' | 'degraded';
  database: SystemHealthDatabase;
  redis: SystemHealthRedis;
  worker: SystemHealthWorker;
}

export interface DashboardSeries {
  label: string;
  points: Array<[number, number]>;
}

export interface DashboardPanel {
  id: string;
  title: string;
  unit: string;
  value: number | null;
  series: DashboardSeries[];
}

export interface SystemDashboardResponse {
  available: boolean;
  window_secs: number;
  step_secs: number;
  stats: DashboardPanel[];
  charts: DashboardPanel[];
}

export const getSystemDashboard =
  (): Promise<SystemDashboardResponse> =>
    httpClient.request<SystemDashboardResponse>('/api/admin/v1/system/dashboard');

export interface DlqEntry {
  id: string;
  request_id: string;
  error: string;
  error_kind: string;
  replayable: boolean;
  replay_count: number;
  failed_at: string;
  source_id: string;
}

export interface DlqListResponse {
  items: DlqEntry[];
  total: number;
}

export interface DlqReplayResponse {
  replayed: number;
  skipped: number;
  failed: number;
}

export const getSystemHealth = (): Promise<SystemHealthResponse> =>
  httpClient.request<SystemHealthResponse>('/api/admin/v1/system/health');

export const getDlqEntries = (): Promise<DlqListResponse> =>
  httpClient.request<DlqListResponse>('/api/admin/v1/system/dlq');

export const replayDlqEntries = (ids?: string[]): Promise<DlqReplayResponse> =>
  httpClient.request<DlqReplayResponse>('/api/admin/v1/system/dlq/replay', {
    method: 'POST',
    body: ids && ids.length > 0 ? { ids } : {}
  });
