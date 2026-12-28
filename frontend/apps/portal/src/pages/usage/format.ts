import dayjs, { type Dayjs } from 'dayjs';
import type {
  UsageGroupBy,
  UsageReportItem,
  UsageStatus
} from '../../api/usage';

const SHANGHAI_OFFSET_MS = 8 * 60 * 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;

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
  { value: 'model', label: '按模型' }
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

export const formatCnyDisplay = (micro: number): string => {
  if (!Number.isFinite(micro)) {
    return '—';
  }
  const sign = micro < 0 ? '-' : '';
  const cents = Math.round(Math.abs(micro) / 10_000);
  const whole = Math.floor(cents / 100);
  const fraction = String(cents % 100).padStart(2, '0');
  const grouped = String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `${sign}¥${grouped}.${fraction}`;
};

export const formatInteger = (value: number): string => {
  if (!Number.isFinite(value)) {
    return '—';
  }
  return String(Math.trunc(value)).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
};

export const formatCompactNumber = (value: number): string => {
  if (!Number.isFinite(value)) {
    return '—';
  }
  const absolute = Math.abs(value);
  if (absolute === 0) {
    return '0';
  }
  if (absolute >= 1_000_000_000) {
    return `${(value / 1_000_000_000).toFixed(2)}B`;
  }
  if (absolute >= 1_000_000) {
    return `${(value / 1_000_000).toFixed(2)}M`;
  }
  if (absolute >= 1_000) {
    return `${(value / 1_000).toFixed(1)}k`;
  }
  if (absolute >= 100) {
    return String(Math.round(value));
  }
  if (absolute >= 10) {
    return value.toFixed(1);
  }
  return value.toFixed(2);
};

export const formatSuccessRate = (rate: number): string => {
  if (!Number.isFinite(rate)) {
    return '—';
  }
  return `${(rate * 100).toFixed(2)}%`;
};

export const formatDateTime = (value: string): string =>
  value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '—';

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

export const requestKeyLabel = (item: {
  key_prefix?: string | null;
  key_name?: string | null;
}): string => item.key_name || item.key_prefix || '—';

export const totalCacheTokens = (item: {
  cached_input_tokens?: number | null;
  cache_write_tokens?: number | null;
}): number =>
  (item.cached_input_tokens ?? 0) + (item.cache_write_tokens ?? 0);

const shanghaiDayStartMs = (value: Dayjs): number =>
  Date.UTC(value.year(), value.month(), value.date()) - SHANGHAI_OFFSET_MS;

export const toShanghaiStart = (value: Dayjs): string =>
  new Date(shanghaiDayStartMs(value)).toISOString();

export const toShanghaiEnd = (value: Dayjs): string => {
  const endIso = new Date(
    shanghaiDayStartMs(value) + DAY_MS - 1
  ).toISOString();
  return `${endIso.slice(0, -1)}999Z`;
};

export interface ShanghaiTodayRange {
  from: string;
  to: string;
  dayjsStart: Dayjs;
  dayjsEnd: Dayjs;
}

export interface UsageDatePreset {
  label: string;
  value: [Dayjs, Dayjs];
}

/**
 * 返回 Asia/Shanghai（固定 UTC+8）今天 00:00:00.000 ~ 23:59:59.999999 的 UTC ISO
 * （微秒级闭区间末端），以及用于 DatePicker 回显的本地日历 Date 对象；不依赖运行环境时区。
 */
export const shanghaiTodayRange = (
  now: Date = new Date()
): ShanghaiTodayRange => {
  const shifted = new Date(now.getTime() + SHANGHAI_OFFSET_MS);
  const todayText = `${shifted.getUTCFullYear()}-${String(
    shifted.getUTCMonth() + 1
  ).padStart(2, '0')}-${String(shifted.getUTCDate()).padStart(2, '0')}`;
  const startMs =
    Date.UTC(
      shifted.getUTCFullYear(),
      shifted.getUTCMonth(),
      shifted.getUTCDate()
    ) - SHANGHAI_OFFSET_MS;
  const endIso = new Date(startMs + DAY_MS - 1).toISOString();
  return {
    from: new Date(startMs).toISOString(),
    to: `${endIso.slice(0, -1)}999Z`,
    dayjsStart: dayjs(todayText),
    dayjsEnd: dayjs(todayText)
  };
};

export const initialUsageRange = (): [Dayjs, Dayjs] => {
  const today = shanghaiTodayRange();
  return [today.dayjsStart, today.dayjsEnd];
};

export const shanghaiRecentRange = (
  days: number,
  now: Date = new Date()
): ShanghaiTodayRange => {
  const today = shanghaiTodayRange(now);
  const count = Math.max(1, Math.trunc(days));
  const start = today.dayjsStart.subtract(count - 1, 'day');
  return {
    from: toShanghaiStart(start),
    to: today.to,
    dayjsStart: start,
    dayjsEnd: today.dayjsEnd
  };
};

export const shanghaiMonthRange = (
  now: Date = new Date()
): ShanghaiTodayRange => {
  const today = shanghaiTodayRange(now);
  const start = today.dayjsStart.startOf('month');
  return {
    from: toShanghaiStart(start),
    to: today.to,
    dayjsStart: start,
    dayjsEnd: today.dayjsEnd
  };
};

export const shanghaiDatePresets = (): UsageDatePreset[] => {
  const today = shanghaiTodayRange();
  const end = today.dayjsEnd;
  return [
    { label: '今天', value: [today.dayjsStart, today.dayjsEnd] },
    { label: '近 7 天', value: [end.subtract(6, 'day'), end] },
    { label: '近 30 天', value: [end.subtract(29, 'day'), end] }
  ];
};

export const reportRowKey = (
  row: UsageReportItem,
  groupBy: UsageGroupBy
): string => {
  let dimension: string;
  switch (groupBy) {
    case 'model':
      dimension = `model:${row.model ?? ''}`;
      break;
    case 'key':
    default:
      dimension = `key:${row.key_id ?? ''}|${row.key_prefix ?? ''}|${row.key_name ?? ''}`;
      break;
  }
  return `${dimension}|${row.requests}|${row.total_tokens}|${row.cost_micro}`;
};
