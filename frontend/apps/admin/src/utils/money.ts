const YUAN_PATTERN = /^[+-]?\d+(\.\d{1,2})?$/;

export const formatCents = (cents: number): string => {
  if (!Number.isFinite(cents)) {
    return '--';
  }
  const value = Math.trunc(cents);
  const negative = value < 0;
  const absolute = Math.abs(value);
  const yuan = Math.floor(absolute / 100);
  const fraction = String(absolute % 100).padStart(2, '0');
  const grouped = String(yuan).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `${negative ? '-' : ''}${grouped}.${fraction}`;
};

export const parseYuanToCents = (text: string): number | null => {
  const trimmed = text.trim();
  if (!YUAN_PATTERN.test(trimmed)) {
    return null;
  }
  const negative = trimmed.startsWith('-');
  const unsigned = trimmed.replace(/^[+-]/, '');
  const [integerPart, fractionPart = ''] = unsigned.split('.');
  const cents =
    Number(integerPart) * 100 + Number(fractionPart.padEnd(2, '0'));
  if (!Number.isSafeInteger(cents)) {
    return null;
  }
  return negative && cents !== 0 ? -cents : cents;
};
