const SHANGHAI_OFFSET_MS = 8 * 60 * 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;

export interface ShanghaiDayParts {
  year: number;
  month: number;
  day: number;
}

export interface ShanghaiRange {
  from: string;
  to: string;
}

export const shanghaiDayParts = (now: Date = new Date()): ShanghaiDayParts => {
  const shifted = new Date(now.getTime() + SHANGHAI_OFFSET_MS);
  return {
    year: shifted.getUTCFullYear(),
    month: shifted.getUTCMonth() + 1,
    day: shifted.getUTCDate()
  };
};

export const shanghaiDayRange = (
  parts: ShanghaiDayParts
): ShanghaiRange => {
  const startMs =
    Date.UTC(parts.year, parts.month - 1, parts.day) - SHANGHAI_OFFSET_MS;
  const endIso = new Date(startMs + DAY_MS - 1).toISOString();
  return {
    from: new Date(startMs).toISOString(),
    to: `${endIso.slice(0, -1)}999Z`
  };
};

export const shanghaiTodayRange = (now: Date = new Date()): ShanghaiRange =>
  shanghaiDayRange(shanghaiDayParts(now));

export const shanghaiRecentRange = (
  days: number,
  now: Date = new Date()
): ShanghaiRange => {
  const today = shanghaiDayParts(now);
  const count = Math.max(1, Math.trunc(days));
  const startMs =
    Date.UTC(today.year, today.month - 1, today.day) -
    SHANGHAI_OFFSET_MS -
    (count - 1) * DAY_MS;
  const endIso = new Date(
    Date.UTC(today.year, today.month - 1, today.day) -
      SHANGHAI_OFFSET_MS +
      DAY_MS -
      1
  ).toISOString();
  return {
    from: new Date(startMs).toISOString(),
    to: `${endIso.slice(0, -1)}999Z`
  };
};

export const formatDateTimeShanghai = (
  value: string | number | Date | null | undefined,
  fallback = '—'
): string => {
  if (value === null || value === undefined || value === '') {
    return fallback;
  }
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime())) {
    return fallback;
  }
  const shifted = new Date(date.getTime() + SHANGHAI_OFFSET_MS);
  const pad = (part: number) => String(part).padStart(2, '0');
  return `${shifted.getUTCFullYear()}-${pad(shifted.getUTCMonth() + 1)}-${pad(
    shifted.getUTCDate()
  )} ${pad(shifted.getUTCHours())}:${pad(shifted.getUTCMinutes())}:${pad(
    shifted.getUTCSeconds()
  )}`;
};
