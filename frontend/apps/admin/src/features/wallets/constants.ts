import type { LedgerKind } from '../../api/wallets';

export const LEDGER_KIND_LABELS: Record<LedgerKind, string> = {
  reserve: '预扣',
  commit: '确认扣费',
  refund: '退还',
  topup: '充值入账',
  recharge_approve: '充值审核通过',
  recharge_reject: '充值审核驳回',
  adjust: '调账'
};

export const LEDGER_KIND_COLORS: Record<LedgerKind, string> = {
  reserve: 'orange',
  commit: 'blue',
  refund: 'cyan',
  topup: 'green',
  recharge_approve: 'green',
  recharge_reject: 'red',
  adjust: 'purple'
};

export const CURRENCY_OPTIONS = [
  { label: 'CNY 人民币', value: 'CNY' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
