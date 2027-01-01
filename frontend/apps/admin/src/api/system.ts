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
  grafana_url: string;
}

export const getSystemHealth = (): Promise<SystemHealthResponse> =>
  httpClient.request<SystemHealthResponse>('/api/admin/v1/system/health');
