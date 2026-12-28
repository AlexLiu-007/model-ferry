import dayjs, { type Dayjs } from 'dayjs';
import utc from 'dayjs/plugin/utc';
import type {
  UsageGroupBy,
  UsageReportItem,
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
  { value: 'tenant', label: '按租户' },
  { value: 'key', label: '按 Key' },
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

export const formatSaleDiscountSource = (
  source: string | null | undefined
): string => {
  switch (source) {
    case 'tenant_discount':
      return '租户专属';
    case 'tenant_group':
      return '租户分组';
    case 'model_discount':
      return '模型折扣';
    default:
      return '无';
  }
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

const saleDiscountSourceLabel = (
  source: string | null | undefined
): string => {
  if (!source || source === 'none') {
    return '';
  }
  if (source === 'mixed') {
    return '多来源';
  }
  return formatSaleDiscountSource(source);
};

export const formatSaleDiscount = (
  bp: number | null | undefined,
  source?: string | null
): string => {
  if (bp === null || bp === undefined || !Number.isFinite(bp)) {
    return '—';
  }
  const label = saleDiscountSourceLabel(source);
  return label
    ? `${formatMultiplierBp(bp)}（${label}）`
    : formatMultiplierBp(bp);
};

export const formatSaleDiscountRange = (
  bpMin: number | null | undefined,
  bpMax: number | null | undefined,
  source?: string | null
): string => {
  if (
    bpMin === null ||
    bpMin === undefined ||
    bpMax === null ||
    bpMax === undefined ||
    !Number.isFinite(bpMin) ||
    !Number.isFinite(bpMax)
  ) {
    return '—';
  }
  if (bpMin === bpMax) {
    return formatSaleDiscount(bpMin, source);
  }
  const label = saleDiscountSourceLabel(source);
  return `${formatMultiplierBp(bpMin)}–${formatMultiplierBp(bpMax)}${
    label ? `（${label}）` : ''
  }`;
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

export const requestKeyLabel = (item: {
  key_prefix?: string | null;
  key_name?: string | null;
}): string => item.key_name || item.key_prefix || '—';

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
