import dayjs from 'dayjs';
import { formatMicroCny } from '../utils/money';
import { httpClient } from './http';

export interface WalletSummary {
  balance: number;
  currency: string;
  updated_at: string;
}

const WALLET_PATH = '/api/portal/v1/wallet';

export const WALLET_QUERY_KEY = ['portal-wallet'] as const;

export const getWallet = ({
  signal
}: { signal?: AbortSignal } = {}): Promise<WalletSummary> =>
  httpClient.request<WalletSummary>(WALLET_PATH, { signal });

export const formatWalletBalance = (wallet: WalletSummary): string => {
  const amount = formatMicroCny(wallet.balance);
  return wallet.currency === 'CNY'
    ? `¥${amount}`
    : `${wallet.currency} ${amount}`;
};

export const formatWalletUpdatedAt = (updatedAt: string): string => {
  if (!updatedAt) {
    return '—';
  }
  const parsed = dayjs(updatedAt);
  return parsed.isValid() ? parsed.format('YYYY-MM-DD HH:mm:ss') : '—';
};
