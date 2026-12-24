import { httpClient } from './http';

export interface WalletRecord {
  id: string;
  tenant_id: string;
  tenant_name: string;
  balance: number;
  frozen: number;
  credit_limit: number;
  currency: string;
  version: number;
  created_at: string;
  updated_at: string;
}

export interface WalletListResponse {
  items: WalletRecord[];
  total: number;
  page: number;
  page_size: number;
}

export interface WalletListParams {
  page: number;
  pageSize: number;
  tenantId?: string;
  currency?: string;
}

export type LedgerKind =
  | 'reserve'
  | 'commit'
  | 'refund'
  | 'topup'
  | 'recharge_approve'
  | 'recharge_reject'
  | 'adjust';

export interface LedgerEntryRecord {
  id: string;
  idempotency_key: string;
  tenant_id: string;
  wallet_id: string;
  user_id: string | null;
  kind: LedgerKind;
  amount: number;
  balance_after: number;
  ref_id: string | null;
  operator_type: string | null;
  operator_id: string | null;
  note: string;
  created_at: string;
}

export interface LedgerListResponse {
  items: LedgerEntryRecord[];
  total: number;
  page: number;
  page_size: number;
}

export const WALLETS_PATH = '/api/admin/v1/wallets';
export const TENANTS_PATH = '/api/admin/v1/tenants';

export const listWalletsRequest = ({
  page,
  pageSize,
  tenantId,
  currency
}: WalletListParams): Promise<WalletListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  if (tenantId) {
    query.set('tenant_id', tenantId);
  }
  if (currency) {
    query.set('currency', currency);
  }
  return httpClient.request<WalletListResponse>(
    `${WALLETS_PATH}?${query.toString()}`
  );
};

export const getTenantWalletRequest = (
  tenantId: string
): Promise<WalletRecord> =>
  httpClient.request<WalletRecord>(
    `${TENANTS_PATH}/${encodeURIComponent(tenantId)}/wallet`
  );

export const listTenantLedgerRequest = (
  tenantId: string,
  page: number,
  pageSize: number
): Promise<LedgerListResponse> => {
  const query = new URLSearchParams({
    page: String(page),
    page_size: String(pageSize)
  });
  return httpClient.request<LedgerListResponse>(
    `${TENANTS_PATH}/${encodeURIComponent(tenantId)}/wallet/ledger?${query.toString()}`
  );
};

export const formatAmountYuan = (amount: number): string => {
  if (!Number.isFinite(amount)) {
    return '--';
  }
  const negative = amount < 0;
  const absolute = Math.abs(Math.trunc(amount));
  const yuan = Math.floor(absolute / 100);
  const cents = String(absolute % 100).padStart(2, '0');
  return `${negative ? '-' : ''}${yuan}.${cents}`;
};
