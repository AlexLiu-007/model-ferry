import { ApiError } from '@model-ferry/shared-http';
import { getStoredToken } from '../auth/auth-storage';
import { httpClient } from './http';

export type RechargeStatus = 'pending' | 'approved' | 'rejected';

export interface AdminRechargeOrder {
  id: string;
  tenant_id: string;
  tenant_name: string;
  amount: number;
  currency: string;
  transfer_ref: string;
  remark: string;
  status: RechargeStatus;
  submitted_by: string;
  submitted_by_email: string;
  reviewed_by: string | null;
  reviewed_at: string | null;
  review_remark: string | null;
  created_at: string;
}

export interface RechargeAttachmentMeta {
  id: string;
  file_name: string;
  content_type: string;
  size_bytes: number;
}

export interface RechargeOrderListResponse {
  items: AdminRechargeOrder[];
  total: number;
  page: number;
  page_size: number;
}

export interface RechargeOrderDetailResponse {
  order: AdminRechargeOrder;
  attachments: RechargeAttachmentMeta[];
}

export interface WalletSnapshot {
  balance: number;
  version: number;
}

export interface ApproveRechargeOrderResponse {
  order: AdminRechargeOrder;
  wallet: WalletSnapshot;
}

export interface RejectRechargeOrderResponse {
  order: AdminRechargeOrder;
}

export interface AdjustWalletInput {
  amount: number;
  reason: string;
  idempotency_key?: string;
}

export interface AdjustWalletResponse {
  wallet: WalletSnapshot;
  ledger: {
    id: string;
    kind: string;
    amount: number;
    balance_after: number;
    idempotency_key: string;
  };
}

export interface RechargeOrderListParams {
  status?: RechargeStatus;
  tenant_id?: string;
  keyword?: string;
  page: number;
  page_size: number;
}

const RECHARGE_PATH = '/api/admin/v1/recharge-orders';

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
  tenant_id,
  keyword,
  page,
  page_size
}: RechargeOrderListParams): Promise<RechargeOrderListResponse> =>
  httpClient.request<RechargeOrderListResponse>(
    `${RECHARGE_PATH}?${toQuery({
      status,
      tenant_id,
      keyword,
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

export const approveRechargeOrder = (
  id: string,
  reviewRemark?: string
): Promise<ApproveRechargeOrderResponse> => {
  const remark = reviewRemark?.trim();
  const body = remark ? { review_remark: remark } : {};
  return httpClient.request<ApproveRechargeOrderResponse>(
    `${RECHARGE_PATH}/${encodeURIComponent(id)}/approve`,
    { method: 'POST', body }
  );
};

export const rejectRechargeOrder = (
  id: string,
  reviewRemark: string
): Promise<RejectRechargeOrderResponse> =>
  httpClient.request<RejectRechargeOrderResponse>(
    `${RECHARGE_PATH}/${encodeURIComponent(id)}/reject`,
    { method: 'POST', body: { review_remark: reviewRemark.trim() } }
  );

export const adjustWallet = (
  tenantId: string,
  input: AdjustWalletInput
): Promise<AdjustWalletResponse> => {
  const body: AdjustWalletInput = {
    amount: input.amount,
    reason: input.reason
  };
  if (input.idempotency_key) {
    body.idempotency_key = input.idempotency_key;
  }
  return httpClient.request<AdjustWalletResponse>(
    `/api/admin/v1/tenants/${encodeURIComponent(tenantId)}/wallet/adjust`,
    { method: 'POST', body }
  );
};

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
