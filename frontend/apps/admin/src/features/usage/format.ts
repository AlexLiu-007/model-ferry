import dayjs, { type Dayjs } from 'dayjs';
import utc from 'dayjs/plugin/utc';
import type {
  UsageGroupBy,
  UsageReportItem,
  UsageRequestItem,
  UsageStatus
} from '../../api/usage';

dayjs.extend(utc);

export const STATUS_META: Record<
  UsageStatus,
  { label: string; color: string }
> = {
  success: { label: '成功', color: 'green' },
  error: { label: '失败', color: 'red' },
  canceled: { label: '已取消', color: 'default' }
};

export const STATUS_OPTIONS = (
  Object.keys(STATUS_META) as UsageStatus[]
).map((value) => ({ value, label: STATUS_META[value].label }));

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export const GROUP_BY_OPTIONS = [
  { value: 'key', label: '按 Key' },
  { value: 'tenant', label: '按租户' },
  { value: 'model', label: '按模型' },
  { value: 'channel', label: '按渠道' }
] as const;

export const formatMicroAmount = (micro: number): string => {
  if (!Number.isFinite(micro)) {
    return '—';
  }
  const sign = micro < 0 ? '-' : '';
  const absolute = Math.abs(Math.trunc(micro));
  const whole = Math.floor(absolute / 1_000_000);
  const fraction = String(absolute % 1_000_000)
    .padStart(6, '0')
    .replace(/0+$/, '');
  const grouped = String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return fraction ? `${sign}${grouped}.${fraction}` : `${sign}${grouped}`;
};

export const formatMultiplierBp = (bp: number | null | undefined): string => {
  if (bp === null || bp === undefined || !Number.isFinite(bp)) {
    return '—';
  }
  const value = (bp / 10000)
    .toFixed(4)
    .replace(/0+$/, '')
    .replace(/\.$/, '');
  return `${value}×`;
};

export const formatRate = (value: number | null | undefined): string => {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return '—';
  }
  return value
    .toFixed(6)
    .replace(/0+$/, '')
    .replace(/\.$/, '');
};

export const formatInteger = (value: number): string => {
  if (!Number.isFinite(value)) {
    return '—';
  }
  return String(Math.trunc(value)).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
};

export const formatSuccessRate = (rate: number): string => {
  if (!Number.isFinite(rate)) {
    return '—';
  }
  return `${(rate * 100).toFixed(2)}%`;
};

export const formatDateTime = (value: string): string =>
  value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '—';

export const requestKeyLabel = (
  item: Pick<UsageRequestItem, 'key_prefix' | 'key_name'>
): string => {
  if (item.key_name) {
    return item.key_prefix ? `${item.key_prefix} · ${item.key_name}` : item.key_name;
  }
  return item.key_prefix || '—';
};

export const toUtcStart = (value: Dayjs): string =>
  dayjs.utc(value.format('YYYY-MM-DD')).startOf('day').toISOString();

export const toUtcEnd = (value: Dayjs): string =>
  dayjs.utc(value.format('YYYY-MM-DD')).endOf('day').toISOString();

export const reportRowKey = (
  row: UsageReportItem,
  groupBy: UsageGroupBy
): string => {
  let dimension: string;
  switch (groupBy) {
    case 'tenant':
      dimension = `tenant:${row.tenant_id ?? ''}|${row.tenant_name ?? ''}`;
      break;
    case 'model':
      dimension = `model:${row.model ?? ''}`;
      break;
    case 'channel':
      dimension = `channel:${row.channel_id ?? ''}|${row.channel_name ?? ''}`;
      break;
    case 'key':
    default:
      dimension = `key:${row.key_id ?? ''}|${row.key_prefix ?? ''}|${row.key_name ?? ''}`;
      break;
  }
  return `${dimension}|${row.requests}|${row.total_tokens}|${row.cost_micro}`;
};
