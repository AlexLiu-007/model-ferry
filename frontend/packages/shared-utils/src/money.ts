const YUAN_PATTERN = /^[+-]?\d+(\.\d{1,2})?$/;

const MICRO_PER_YUAN = 1_000_000;
const MICRO_PER_CENT = 10_000;
const MAX_MICRO_CNY = 1_000_000_000_000_000;

const CURRENCY_SYMBOLS: Record<string, string> = {
  CNY: '¥',
  USD: '$'
};

export const currencySymbol = (currency?: string | null): string => {
  const code = (currency ?? 'CNY').trim().toUpperCase() || 'CNY';
  return CURRENCY_SYMBOLS[code] ?? `${code} `;
};

export interface FormatMoneyOptions {
  precision?: number;
  trim?: boolean;
  symbol?: boolean;
  rounding?: 'round' | 'truncate';
}

export const formatMoney = (
  micro: number,
  currency = 'CNY',
  options: FormatMoneyOptions = {}
): string => {
  if (!Number.isFinite(micro)) {
    return '--';
  }
  const precision = Math.min(6, Math.max(0, Math.trunc(options.precision ?? 2)));
  const trim = options.trim ?? false;
  const showSymbol = options.symbol ?? true;
  const rounding = options.rounding ?? 'round';
  const value = Math.trunc(micro);
  const negative = value < 0;
  const absolute = Math.abs(value);
  const factor = 10 ** (6 - precision);
  const scaled =
    rounding === 'round'
      ? Math.floor((absolute + factor / 2) / factor)
      : Math.floor(absolute / factor);
  const unit = 10 ** precision;
  const whole = Math.floor(scaled / unit);
  let fraction = String(scaled % unit).padStart(precision, '0');
  if (trim && precision > 0) {
    fraction = fraction.replace(/0+$/, '');
  }
  const grouped = String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const numberText =
    precision > 0 && fraction.length > 0
      ? `${grouped}.${fraction}`
      : precision > 0 && !trim
        ? `${grouped}.${'0'.repeat(precision)}`
        : grouped;
  const prefix = showSymbol ? currencySymbol(currency) : '';
  return `${negative && scaled !== 0 ? '-' : ''}${prefix}${numberText}`;
};

export const formatMoneyExact = (
  micro: number,
  currency = 'CNY',
  options: Omit<FormatMoneyOptions, 'precision' | 'trim'> = {}
): string =>
  formatMoney(micro, currency, {
    precision: 6,
    trim: true,
    ...options
  });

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
