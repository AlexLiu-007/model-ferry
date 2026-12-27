const YUAN_PATTERN = /^[+-]?\d+(\.\d{1,2})?$/;

const MICRO_PER_YUAN = 1_000_000;
const MICRO_PER_CENT = 10_000;
const MAX_MICRO_CNY = 1_000_000_000_000_000;

export const formatMicroCny = (micro: number): string => {
  if (!Number.isFinite(micro)) {
    return '--';
  }
  const value = Math.trunc(micro);
  const negative = value < 0;
  const absolute = Math.abs(value);
  const cents = Math.floor(absolute / MICRO_PER_CENT);
  const yuan = Math.floor(cents / 100);
  const fraction = String(cents % 100).padStart(2, '0');
  const grouped = String(yuan).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `${negative ? '-' : ''}${grouped}.${fraction}`;
};

export const formatMicroCnyExact = (micro: number): string => {
  if (!Number.isFinite(micro)) {
    return '--';
  }
  const value = Math.trunc(micro);
  const negative = value < 0;
  const absolute = Math.abs(value);
  const yuan = Math.floor(absolute / MICRO_PER_YUAN);
  const microPart = absolute % MICRO_PER_YUAN;
  let fraction = String(microPart).padStart(6, '0').replace(/0+$/, '');
  if (fraction.length < 2) {
    fraction = fraction.padEnd(2, '0');
  }
  const grouped = String(yuan).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `${negative ? '-' : ''}${grouped}.${fraction}`;
};

export const parseYuanToMicroCny = (text: string): number | null => {
  const trimmed = text.trim();
  if (!YUAN_PATTERN.test(trimmed)) {
    return null;
  }
  const negative = trimmed.startsWith('-');
  const unsigned = trimmed.replace(/^[+-]/, '');
  const [integerPart, fractionPart = ''] = unsigned.split('.');
  const fractionCents = Number(fractionPart.padEnd(2, '0'));
  const micro =
    Number(integerPart) * MICRO_PER_YUAN + fractionCents * MICRO_PER_CENT;
  if (!Number.isSafeInteger(micro) || micro > MAX_MICRO_CNY) {
    return null;
  }
  return negative && micro !== 0 ? -micro : micro;
};
