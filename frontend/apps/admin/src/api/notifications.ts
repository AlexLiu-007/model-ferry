import { httpClient } from './http';

export interface NotificationItem {
  id: string;
  kind: string;
  title: string;
  body: string;
  action_url: string | null;
  read_at: string | null;
  created_at: string;
}

export interface NotificationListResponse {
  items: NotificationItem[];
  unread_count: number;
}

const BASE = '/api/admin/v1/notifications';

export const listNotifications = (): Promise<NotificationListResponse> =>
  httpClient.request<NotificationListResponse>(`${BASE}/`);

export const markNotificationRead = (id: string): Promise<void> =>
  httpClient.request<void>(`${BASE}/${id}/read`, { method: 'POST' });

export const markAllNotificationsRead = (): Promise<{ updated: number }> =>
  httpClient.request<{ updated: number }>(`${BASE}/read-all`, {
    method: 'POST'
  });
