import { httpClient } from './http';

export interface HolidayRecord {
  date: string;
  name: string;
  timezone: string;
  created_at: string;
}

export interface HolidayListResponse {
  items: HolidayRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface HolidayListParams {
  year?: number;
  page: number;
  pageSize: number;
}

export interface CreateHolidayInput {
  date: string;
  name: string;
  timezone?: string;
}

export const HOLIDAYS_PATH = '/api/admin/v1/holidays';

export const listHolidays = ({
  year,
  page,
  pageSize
}: HolidayListParams): Promise<HolidayListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (year) {
    query.set('year', String(year));
  }
  return httpClient.request<HolidayListResponse>(
    `${HOLIDAYS_PATH}?${query.toString()}`
  );
};

export const createHoliday = (
  input: CreateHolidayInput
): Promise<HolidayRecord> =>
  httpClient.request<HolidayRecord>(HOLIDAYS_PATH, {
    method: 'POST',
    body: input
  });

export const deleteHoliday = (date: string): Promise<void> =>
  httpClient.request<void>(
    `${HOLIDAYS_PATH}/${encodeURIComponent(date)}`,
    { method: 'DELETE' }
  );
