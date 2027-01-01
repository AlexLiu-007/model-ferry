import { httpClient } from './http';

export interface PortalNotificationItem {
  id: string;
  kind: string;
  title: string;
  body: string;
  action_url: string | null;
  read_at: string | null;
  created_at: string;
}

export interface PortalNotificationListResponse {
  items: PortalNotificationItem[];
  unread_count: number;
}

const BASE = '/api/portal/v1/notifications';

export const listNotifications = (): Promise<PortalNotificationListResponse> =>
  httpClient.request<PortalNotificationListResponse>(`${BASE}/`);

export const markNotificationRead = (id: string): Promise<void> =>
  httpClient.request<void>(`${BASE}/${id}/read`, { method: 'POST' });

export const markAllNotificationsRead = (): Promise<{ updated: number }> =>
  httpClient.request<{ updated: number }>(`${BASE}/read-all`, {
    method: 'POST'
  });
