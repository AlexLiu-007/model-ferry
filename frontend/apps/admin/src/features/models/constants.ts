import type { GroupStatus } from '../../api/groups';
import type { ModelAliasStatus } from '../../api/models';
import type { RouteTargetTransform } from '../../api/route-targets';

export const STATUS_LABELS = {
  active: '启用',
  disabled: '停用'
} as const;

export const STATUS_OPTIONS: {
  label: string;
  value: ModelAliasStatus | GroupStatus;
}[] = [
  { label: STATUS_LABELS.active, value: 'active' },
  { label: STATUS_LABELS.disabled, value: 'disabled' }
];

export const TRANSFORM_OPTIONS: {
  label: string;
  value: RouteTargetTransform;
}[] = [
  { label: 'passthrough（透传）', value: 'passthrough' },
  { label: 'canonical（归一）', value: 'canonical' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export const MODEL_NAME_PATTERN = /^[A-Za-z0-9._:/-]+$/;

export const PRICE_UNIT_HELPER =
  '价格统一以定价币种 micro 整数输入（1 单位 = 1,000,000 micro，按 per_units 计价）';

export const MAX_PRICE_VALUE = 1_000_000_000_000_000;

export const MAX_PER_UNITS = 1_000_000_000;

export const MAX_MARKUP_BP = 100_000;

export const MULTIPLIER_MIN = 0.0001;

export const MULTIPLIER_MAX = 10.0;

export const formatMultiplier = (multiplierBp: number): string => {
  if (!Number.isFinite(multiplierBp)) {
    return '—';
  }
  const value = (multiplierBp / 10000)
    .toFixed(4)
    .replace(/0+$/, '')
    .replace(/\.$/, '');
  return `${value}×`;
};
