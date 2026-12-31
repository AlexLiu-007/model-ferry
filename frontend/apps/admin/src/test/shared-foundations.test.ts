import { describe, expect, it } from 'vitest';
import { fetchAllPages } from '@model-ferry/shared-http';
import {
  formatDateTimeShanghai,
  formatMoney,
  formatMoneyExact,
  shanghaiTodayRange
} from '@model-ferry/shared-utils';

describe('shared foundation utilities', () => {
  it('formats money consistently with currency symbols and precision', () => {
    expect(formatMoney(1_234_567, 'CNY')).toBe('¥1.23');
    expect(formatMoney(-1_234_560_000, 'CNY')).toBe('-¥1,234.56');
    expect(formatMoney(2_000_000, 'USD')).toBe('$2.00');
    expect(formatMoneyExact(1_234_567, 'CNY')).toBe('¥1.234567');
    expect(formatMoney(Number.NaN, 'CNY')).toBe('--');
  });

  it('computes Asia/Shanghai day boundaries and formatting', () => {
    const range = shanghaiTodayRange(new Date('2025-12-31T16:30:00.000Z'));
    expect(range).toEqual({
      from: '2025-12-31T16:00:00.000Z',
      to: '2026-01-01T15:59:59.999999Z'
    });
    expect(formatDateTimeShanghai('2026-01-01T00:00:00Z')).toBe(
      '2026-01-01 08:00:00'
    );
    expect(formatDateTimeShanghai(null)).toBe('—');
  });

  it('loads all pages and reports truncation', async () => {
    const loader = async (page: number, pageSize: number) => {
      const start = (page - 1) * pageSize;
      const count = Math.max(0, Math.min(pageSize, 250 - start));
      return {
        items: Array.from({ length: count }, (_, index) => start + index),
        total: 250
      };
    };
    const result = await fetchAllPages(loader, { pageSize: 100 });
    expect(result.items).toHaveLength(250);
    expect(result.total).toBe(250);
    expect(result.truncated).toBe(false);

    const truncated = await fetchAllPages(loader, { pageSize: 100, maxItems: 150 });
    expect(truncated.items).toHaveLength(150);
    expect(truncated.truncated).toBe(true);
  });
});
