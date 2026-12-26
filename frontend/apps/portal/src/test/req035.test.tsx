import { expect, it } from 'vitest';
import { formatMicroCny, parseYuanToMicroCny } from '../utils/money';

it('门户 micro-CNY 工具：最小 0.01 元与安全整数上限', () => {
  expect(formatMicroCny(0)).toBe('0.00');
  expect(formatMicroCny(10_000)).toBe('0.01');
  expect(formatMicroCny(100_500_000)).toBe('100.50');
  expect(formatMicroCny(-10_000)).toBe('-0.01');
  expect(formatMicroCny(Number.NaN)).toBe('--');

  expect(parseYuanToMicroCny('0.01')).toBe(10_000);
  expect(parseYuanToMicroCny('1')).toBe(1_000_000);
  expect(parseYuanToMicroCny('100.50')).toBe(100_500_000);
  expect(parseYuanToMicroCny('-5')).toBe(-5_000_000);
  expect(parseYuanToMicroCny('1000000000.00')).toBe(1_000_000_000_000_000);
  expect(parseYuanToMicroCny('1000000000.01')).toBeNull();
  expect(parseYuanToMicroCny('0.001')).toBeNull();
  expect(parseYuanToMicroCny('0.00')).toBe(0);
  expect(parseYuanToMicroCny('abc')).toBeNull();
});
