export * from './datetime';
export * from './money';

export const formatDisplayName = (
  displayName: string | null | undefined,
  username: string
): string => {
  const trimmed = displayName?.trim();
  return trimmed ? trimmed : username;
};

export const formatMetric = (
  value: number | null | undefined,
  fallback = '--'
): string => {
  if (value === null || value === undefined || Number.isNaN(value)) {
    return fallback;
  }
  return new Intl.NumberFormat('zh-CN').format(value);
};
