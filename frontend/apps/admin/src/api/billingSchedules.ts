import { httpClient } from './http';
import type { PriceScheduleRule } from './prices';

export type ScheduleRule = PriceScheduleRule;

export interface BillingSchedule {
  id: string;
  name: string;
  description: string;
  timezone: string;
  holiday_calendar: string;
  rules: ScheduleRule[];
  used_by_count: number;
  created_at: string;
  updated_at: string;
}

export interface BillingScheduleListResponse {
  items: BillingSchedule[];
}

export interface CreateBillingScheduleInput {
  name: string;
  description?: string;
  timezone?: string;
  holiday_calendar?: string;
  rules: ScheduleRule[];
}

export interface UpdateBillingScheduleInput {
  name?: string;
  description?: string;
  timezone?: string;
  holiday_calendar?: string;
  rules?: ScheduleRule[];
}

export const BILLING_SCHEDULES_PATH = '/api/admin/v1/billing-schedules';

const schedulePath = (id: string): string =>
  `${BILLING_SCHEDULES_PATH}/${encodeURIComponent(id)}`;

export const listBillingSchedules = async (): Promise<BillingSchedule[]> => {
  const response = await httpClient.request<
    BillingSchedule[] | BillingScheduleListResponse
  >(BILLING_SCHEDULES_PATH);
  return Array.isArray(response) ? response : response.items ?? [];
};

export const createBillingSchedule = (
  input: CreateBillingScheduleInput
): Promise<BillingSchedule> =>
  httpClient.request<BillingSchedule>(BILLING_SCHEDULES_PATH, {
    method: 'POST',
    body: input
  });

export const updateBillingSchedule = (
  id: string,
  input: UpdateBillingScheduleInput
): Promise<BillingSchedule> =>
  httpClient.request<BillingSchedule>(schedulePath(id), {
    method: 'PATCH',
    body: input
  });

export const deleteBillingSchedule = (id: string): Promise<void> =>
  httpClient.request<void>(schedulePath(id), { method: 'DELETE' });
