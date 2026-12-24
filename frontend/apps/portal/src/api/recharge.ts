import { ApiError } from '@model-ferry/shared-http';
import { getStoredToken } from '../auth/auth-storage';
import { httpClient } from './http';

export type RechargeStatus = 'pending' | 'approved' | 'rejected';

export interface RechargeOrderSummary {
  id: string;
  amount: number;
  currency: string;
  transfer_ref: string;
  status: RechargeStatus;
  review_remark: string | null;
  submitted_by: string;
  submitted_by_name: string;
  created_at: string;
  reviewed_at: string | null;
}

export interface RechargeAttachmentMeta {
  id: string;
  file_name: string;
  content_type: string;
  size_bytes: number;
}

export interface RechargeOrderListResponse {
  items: RechargeOrderSummary[];
  total: number;
  page: number;
  page_size: number;
}

export interface RechargeOrderDetailResponse {
  order: RechargeOrderSummary;
  attachments: RechargeAttachmentMeta[];
}

export interface RechargeAttachmentInput {
  file_name: string;
  content_type: string;
  content_base64: string;
}

export interface CreateRechargeOrderInput {
  amount: number;
  transfer_ref: string;
  remark?: string;
  attachments?: RechargeAttachmentInput[];
}

export interface CreatedRechargeOrder {
  id: string;
  status: RechargeStatus;
  amount: number;
  currency: string;
  transfer_ref: string;
  created_at: string;
}

export interface RechargeOrderListParams {
  status?: RechargeStatus;
  page?: number;
  page_size?: number;
}

const RECHARGE_PATH = '/api/portal/v1/recharge-orders';

const toQuery = (params: Record<string, string | undefined>): string => {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value) {
      query.set(key, value);
    }
  }
  return query.toString();
};

export const listRechargeOrders = ({
  status,
  page = 1,
  page_size = 20
}: RechargeOrderListParams = {}): Promise<RechargeOrderListResponse> =>
  httpClient.request<RechargeOrderListResponse>(
    `${RECHARGE_PATH}?${toQuery({
      status,
      page: String(page),
      page_size: String(page_size)
    })}`
  );

export const getRechargeOrder = (
  id: string
): Promise<RechargeOrderDetailResponse> =>
  httpClient.request<RechargeOrderDetailResponse>(
    `${RECHARGE_PATH}/${encodeURIComponent(id)}`
  );

export const createRechargeOrder = (
  input: CreateRechargeOrderInput
): Promise<CreatedRechargeOrder> =>
  httpClient.request<CreatedRechargeOrder>(RECHARGE_PATH, {
    method: 'POST',
    body: input
  });

const triggerDownload = (blob: Blob, fileName: string): void => {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
};

const parseErrorBody = (
  raw: string
): { code?: string; message?: string; request_id?: string } => {
  try {
    const payload = JSON.parse(raw) as {
      error?: { code?: string; message?: string; request_id?: string };
    };
    return payload.error ?? {};
  } catch {
    return {};
  }
};

export const downloadAttachment = async (
  orderId: string,
  attachmentId: string,
  fileName: string
): Promise<void> => {
  const baseUrl = (import.meta.env.VITE_API_BASE_URL ?? '').replace(/\/+$/, '');
  const token = getStoredToken();
  const headers = new Headers();
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  let response: Response;
  try {
    response = await fetch(
      `${baseUrl}${RECHARGE_PATH}/${encodeURIComponent(orderId)}/attachments/${encodeURIComponent(attachmentId)}`,
      { headers }
    );
  } catch {
    throw new ApiError({
      status: 0,
      code: 'network_error',
      message: '网络连接失败，请检查网络或服务状态后重试'
    });
  }
  if (!response.ok) {
    const errorBody = parseErrorBody(await response.text());
    throw new ApiError({
      status: response.status,
      code: errorBody.code ?? `http_${response.status}`,
      message: errorBody.message ?? `下载失败（HTTP ${response.status}）`,
      requestId: errorBody.request_id ?? response.headers.get('x-request-id') ?? undefined
    });
  }
  triggerDownload(await response.blob(), fileName);
};
