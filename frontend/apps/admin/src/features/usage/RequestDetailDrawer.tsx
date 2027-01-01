import { useState, type ReactNode } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Alert, Drawer, Table, Tag, type TableProps } from 'antd';
import {
  UsageDroppedFields,
  UsageErrorPanel,
  parseUsageError
} from '@model-ferry/shared-ui';
import { usePermissions } from '../../auth/usePermissions';
import {
  getUsageRequest,
  type UsageAttemptItem,
  type UsageAuditItem,
  type UsageLedgerItem,
  type UsageRequestDetail,
  type UsageRequestItemDetail
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import { KeyLabel } from './KeyLabel';
import {
  formatDateTime,
  formatInteger,
  formatMicroAmount,
  formatMultiplierBp,
  formatRate,
  formatSaleDiscount,
  STATUS_META
} from './format';

interface RequestDetailDrawerProps {
  requestId: string | null;
  onClose: () => void;
}

const REQUEST_PATHS: Record<string, string> = {
  openai_chat: '/v1/chat/completions',
  openai_responses: '/v1/responses',
  anthropic_messages: '/v1/messages',
  gemini_generate_content: '/v1beta/models/{model}:generateContent'
};

const PROTOCOL_LABELS: Record<string, string> = {
  openai_chat: '对话',
  openai_responses: 'Responses',
  anthropic_messages: 'Messages',
  gemini_generate_content: 'Gemini'
};

const formatDuration = (ms: number | null | undefined): string => {
  if (ms === null || ms === undefined || !Number.isFinite(ms)) {
    return '—';
  }
  const value = Math.trunc(ms);
  if (Math.abs(value) < 1000) {
    return `${value}ms`;
  }
  return `${(value / 1000)
    .toFixed(2)
    .replace(/0+$/, '')
    .replace(/\.$/, '')}s`;
};

const formatMoney = (micro: number, currency: string | null | undefined): string => {
  const amount = formatMicroAmount(micro);
  if (currency === 'CNY') {
    return `¥${amount}`;
  }
  if (currency === 'USD') {
    return `$${amount}`;
  }
  return currency ? `${currency} ${amount}` : amount;
};

interface MetricCardProps {
  label: string;
  value: ReactNode;
  hint?: ReactNode;
  wide?: boolean;
}

const MetricCard = ({ label, value, hint, wide }: MetricCardProps) => (
  <div
    className={`usage-detail-metric${wide ? ' usage-detail-metric--wide' : ''}`}
  >
    <span className="usage-detail-metric__label">{label}</span>
    <strong className="usage-detail-metric__value">{value}</strong>
    {hint ? <span className="usage-detail-metric__hint">{hint}</span> : null}
  </div>
);

const DetailSection = ({
  title,
  children
}: {
  title: string;
  children: ReactNode;
}) => (
  <section className="usage-detail-section">
    <h3 className="usage-detail-section__title">{title}</h3>
    <dl className="usage-detail-rows">{children}</dl>
  </section>
);

const DetailRow = ({
  label,
  children,
  mono
}: {
  label: string;
  children: ReactNode;
  mono?: boolean;
}) => (
  <div className="usage-detail-row">
    <dt>{label}</dt>
    <dd className={mono ? 'usage-detail-row__value--mono' : undefined}>
      {children}
    </dd>
  </div>
);

interface PairedRow {
  key: string;
  leftLabel: string;
  leftValue: ReactNode;
  rightLabel: string;
  rightValue: ReactNode;
}

const PairedDetailSection = ({
  leftTitle,
  rightTitle,
  rows
}: {
  leftTitle: string;
  rightTitle: string;
  rows: PairedRow[];
}) => (
  <section className="usage-detail-pair">
    <div className="usage-detail-pair__heads">
      <h3 className="usage-detail-section__title">{leftTitle}</h3>
      <h3 className="usage-detail-section__title">{rightTitle}</h3>
    </div>
    <div className="usage-detail-pair__rows">
      {rows.map((row) => (
        <div key={row.key} className="usage-detail-pair__row">
          <div className="usage-detail-pair__side">
            <span className="usage-detail-pair__label">{row.leftLabel}</span>
            <span className="usage-detail-pair__value">{row.leftValue}</span>
          </div>
          <div className="usage-detail-pair__side">
            <span className="usage-detail-pair__label">{row.rightLabel}</span>
            <span className="usage-detail-pair__value">{row.rightValue}</span>
          </div>
        </div>
      ))}
    </div>
  </section>
);

const CopyButton = ({ value }: { value: string }) => {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    if (!value) {
      return;
    }
    const finish = () => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    };
    if (navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(value).then(finish).catch(() => undefined);
    }
  };
  return (
    <button
      type="button"
      className="usage-detail-copy"
      onClick={copy}
      disabled={!value}
      aria-label={copied ? '已复制' : '复制'}
      title={copied ? '已复制' : '复制'}
    >
      {copied ? '已复制' : '复制'}
    </button>
  );
};

const attemptColumns: TableProps<UsageAttemptItem>['columns'] = [
  { title: '尝试', dataIndex: 'attempt_index', key: 'attempt_index', width: 64 },
  {
    title: '渠道',
    dataIndex: 'channel_name',
    key: 'channel_name',
    render: (value: string) => value || '—'
  },
  { title: '上游模型', dataIndex: 'upstream_model', key: 'upstream_model' },
  {
    title: '状态',
    dataIndex: 'status',
    key: 'status',
    render: (value: UsageAttemptItem['status']) => (
      <Tag color={value === 'success' ? 'green' : 'red'}>
        {value === 'success' ? '成功' : '失败'}
      </Tag>
    )
  },
  {
    title: '错误分类',
    dataIndex: 'error_class',
    key: 'error_class',
    render: (value: string | null) => value || '—'
  },
  {
    title: 'HTTP',
    dataIndex: 'http_status',
    key: 'http_status',
    render: (value: number | null) => value ?? '—'
  },
  { title: '提示 Token', dataIndex: 'prompt_tokens', key: 'prompt_tokens' },
  {
    title: '补全 Token',
    dataIndex: 'completion_tokens',
    key: 'completion_tokens'
  },
  { title: '总 Token', dataIndex: 'total_tokens', key: 'total_tokens' },
  {
    title: '成本',
    dataIndex: 'cost_micro',
    key: 'cost_micro',
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '首包',
    dataIndex: 'ttft_ms',
    key: 'ttft_ms',
    render: (value: number | null) => (value === null ? '—' : `${value} ms`)
  },
  {
    title: '上游首包',
    dataIndex: 'upstream_ttft_ms',
    key: 'upstream_ttft_ms',
    render: (value: number | null) => (value === null ? '—' : `${value} ms`)
  },
  {
    title: '排队',
    dataIndex: 'queue_ms',
    key: 'queue_ms',
    render: (value: number) => `${value} ms`
  },
  {
    title: '耗时',
    dataIndex: 'duration_ms',
    key: 'duration_ms',
    render: (value: number) => `${value} ms`
  },
  {
    title: '错误信息',
    dataIndex: 'error_message',
    key: 'error_message',
    ellipsis: true,
    render: (value: string) => {
      if (!value) {
        return '—';
      }
      const parsed = parseUsageError(value);
      return <span title={value}>{parsed.message || value}</span>;
    }
  },
  {
    title: '尝试性能',
    dataIndex: 'perf',
    key: 'perf',
    ellipsis: true,
    render: (value: unknown) => compactJson(value)
  },
  {
    title: '时间',
    dataIndex: 'created_at',
    key: 'created_at',
    render: (value: string) => formatDateTime(value)
  }
];

const hasJsonContent = (value: unknown): boolean => {
  if (value === null || value === undefined) {
    return false;
  }
  if (typeof value === 'string') {
    return value.trim() !== '';
  }
  if (Array.isArray(value)) {
    return value.length > 0;
  }
  if (typeof value === 'object') {
    return Object.keys(value as Record<string, unknown>).length > 0;
  }
  return true;
};

const renderJson = (value: unknown): string => {
  if (value === null || value === undefined) {
    return '—';
  }
  if (typeof value === 'string') {
    return value || '—';
  }
  if (!hasJsonContent(value)) {
    return '—';
  }
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return '—';
  }
};

const compactJson = (value: unknown): string => {
  if (!hasJsonContent(value)) {
    return '—';
  }
  if (typeof value === 'string') {
    return value;
  }
  try {
    return JSON.stringify(value);
  } catch {
    return '—';
  }
};

const itemColumns: TableProps<UsageRequestItemDetail>['columns'] = [
  {
    title: '计量项',
    dataIndex: 'item_code',
    key: 'item_code',
    fixed: 'left',
    width: 150,
    render: (value: string) => value || '—'
  },
  {
    title: '别名',
    dataIndex: 'alias_name',
    key: 'alias_name',
    width: 120,
    render: (value: string) => value || '—'
  },
  {
    title: '数量',
    dataIndex: 'quantity_micro',
    key: 'quantity_micro',
    width: 120,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '单位',
    dataIndex: 'unit',
    key: 'unit',
    width: 80,
    render: (value: string) => value || '—'
  },
  {
    title: '档位',
    dataIndex: 'level_key',
    key: 'level_key',
    width: 100,
    render: (value: string) => value || '—'
  },
  {
    title: '单价',
    dataIndex: 'unit_price_micro',
    key: 'unit_price_micro',
    width: 150,
    render: (value: number, record) =>
      `${formatMicroAmount(value)} / ${formatInteger(record.per_units)} ${record.unit}`
  },
  {
    title: '定价金额',
    dataIndex: 'amount_pricing_micro',
    key: 'amount_pricing_micro',
    width: 150,
    render: (value: number, record) =>
      record.pricing_currency
        ? `${record.pricing_currency} ${formatMicroAmount(value)}`
        : formatMicroAmount(value)
  },
  {
    title: '市场折算 CNY',
    dataIndex: 'amount_market_cny_micro',
    key: 'amount_market_cny_micro',
    width: 140,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '实扣 CNY',
    dataIndex: 'amount_cny_micro',
    key: 'amount_cny_micro',
    width: 130,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '换汇成本 CNY',
    dataIndex: 'fx_cost_cny_micro',
    key: 'fx_cost_cny_micro',
    width: 140,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '成本 CNY',
    dataIndex: 'cost_amount_cny_micro',
    key: 'cost_amount_cny_micro',
    width: 130,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '时间规则',
    dataIndex: 'time_rule_key',
    key: 'time_rule_key',
    width: 160,
    render: (value: string | null, record) =>
      `${value || '—'} · ${formatMultiplierBp(record.time_multiplier_bp)}`
  },
  {
    title: '售价折扣',
    dataIndex: 'group_multiplier_bp',
    key: 'group_multiplier_bp',
    width: 150,
    render: (value: number, record) =>
      formatSaleDiscount(value, record.sale_discount_source)
  },
  {
    title: '渠道折扣',
    dataIndex: 'channel_discount_bp',
    key: 'channel_discount_bp',
    width: 100,
    render: (value: number | undefined) =>
      formatMultiplierBp(value ?? 10000)
  },
  {
    title: '上游 Key',
    key: 'channel_key',
    width: 140,
    render: (_value, record) =>
      record.channel_key_label ||
      (record.channel_key_id ? record.channel_key_id.slice(0, 8) : '—')
  },
  {
    title: '汇率',
    key: 'fx_rate',
    width: 240,
    render: (_value, record) =>
      record.pricing_currency === 'CNY'
        ? '—'
        : `${record.pricing_currency}→CNY 市场 ${formatRate(record.fx_market_rate)} / 生效 ${formatRate(record.fx_effective_rate)} / 加价 ${record.fx_markup_bp} bp${record.fx_source ? ` (${record.fx_source})` : ''}`
  },
  {
    title: '映射缺失',
    dataIndex: 'mapping_miss',
    key: 'mapping_miss',
    width: 100,
    render: (value: boolean) =>
      value ? <Tag color="orange">mapping_miss</Tag> : '否'
  },
  {
    title: '错误',
    key: 'error',
    width: 220,
    render: (_value, record) => {
      const hasError =
        hasJsonContent(record.upstream_error) ||
        Boolean(record.error_class) ||
        (record.http_status !== null &&
          (record.http_status < 200 || record.http_status >= 300));
      if (!hasError) {
        return '—';
      }
      const parts: string[] = [];
      if (record.error_class) {
        parts.push(record.error_class);
      }
      if (
        record.http_status !== null &&
        (record.http_status < 200 || record.http_status >= 300)
      ) {
        parts.push(`HTTP ${record.http_status}`);
      }
      const errorText = hasJsonContent(record.upstream_error)
        ? compactJson(record.upstream_error)
        : '';
      return `${parts.join(' · ')}${errorText ? ` · ${errorText}` : ''}` || '—';
    }
  }
];

const findUpstreamError = (detail: UsageRequestDetail): unknown => {
  for (const item of detail.items) {
    if (hasJsonContent(item.upstream_error)) {
      return item.upstream_error;
    }
  }
  return null;
};

interface TimingSegment {
  key: string;
  label: string;
  ms: number;
}

const buildTimingSegments = (detail: UsageRequestDetail): TimingSegment[] => {
  const total = detail.duration_ms > 0 ? detail.duration_ms : 0;
  if (!total) {
    return [];
  }
  const ttft = Math.min(Math.max(detail.ttft_ms ?? 0, 0), total);
  const queue = Math.min(Math.max(detail.queue_ms ?? 0, 0), ttft);
  const wait = Math.max(ttft - queue, 0);
  const output = Math.max(total - ttft, 0);
  const segments: TimingSegment[] = [];
  if (queue > 0) {
    segments.push({ key: 'queue', label: '排队', ms: queue });
  }
  if (wait > 0) {
    segments.push({ key: 'wait', label: '等待首字', ms: wait });
  }
  if (output > 0) {
    segments.push({
      key: 'output',
      label: detail.status === 'success' ? '输出' : '首字后耗时',
      ms: output
    });
  }
  return segments;
};

interface PricingGroup<T> {
  key: string;
  label: string;
  items: T[];
}

const TOKEN_PRICING_GROUPS: Array<{
  key: string;
  label: string;
  matches: (itemCode: string) => boolean;
}> = [
  {
    key: 'input',
    label: '输入',
    matches: (code) => code === 'text_input' || code === 'input'
  },
  {
    key: 'cache_hit',
    label: '缓存命中',
    matches: (code) => code === 'cache_read'
  },
  {
    key: 'cache_write_m',
    label: '缓存写入(min)',
    matches: (code) => code === 'cache_write_m'
  },
  {
    key: 'cache_write_h',
    label: '缓存写入(hour)',
    matches: (code) => code === 'cache_write_h'
  },
  {
    key: 'cache_write_other',
    label: '缓存写入',
    matches: (code) =>
      code.startsWith('cache_write') || code === 'cache_creation'
  },
  {
    key: 'output',
    label: '输出',
    matches: (code) => code === 'text_output' || code === 'output'
  }
];

const groupPricingItems = <T extends { item_code: string }>(
  items: T[]
): Array<PricingGroup<T>> => {
  const buckets = new Map<string, T[]>();
  const other: T[] = [];
  for (const item of items) {
    const group = TOKEN_PRICING_GROUPS.find((candidate) =>
      candidate.matches(item.item_code)
    );
    if (!group) {
      other.push(item);
      continue;
    }
    const bucket = buckets.get(group.key);
    if (bucket) {
      bucket.push(item);
    } else {
      buckets.set(group.key, [item]);
    }
  }
  const groups: Array<PricingGroup<T>> = [];
  for (const group of TOKEN_PRICING_GROUPS) {
    const bucket = buckets.get(group.key);
    if (bucket && bucket.length > 0) {
      groups.push({ key: group.key, label: group.label, items: bucket });
    }
  }
  if (other.length > 0) {
    groups.push({ key: 'other', label: '其他', items: other });
  }
  return groups;
};

const DetailBody = ({ detail }: { detail: UsageRequestDetail }) => {
  const { can } = usePermissions();
  const canFinancial = can('usage:financial');
  const statusMeta = STATUS_META[detail.status];
  const upstreamError = findUpstreamError(detail);
  const providerName =
    detail.items.find((item) => item.provider_name)?.provider_name ?? '';
  const stream = detail.items.some((item) => item.stream);
  const outputTps =
    detail.items.find((item) => item.output_tps !== null)?.output_tps ?? null;
  const upstreamDuration =
    detail.items.find((item) => item.upstream_duration_ms > 0)
      ?.upstream_duration_ms ?? null;
  const endpoint =
    REQUEST_PATHS[detail.entry_protocol] ?? detail.entry_protocol ?? '—';
  const droppedFields = detail.dropped_fields ?? [];
  const protocolTag =
    PROTOCOL_LABELS[detail.entry_protocol] ??
    detail.entry_protocol ??
    '未知协议';
  const timingSegments = buildTimingSegments(detail);
  const totalDuration = detail.duration_ms > 0 ? detail.duration_ms : 0;
  const statusTone =
    detail.status === 'success'
      ? 'success'
      : detail.status === 'canceled'
        ? 'canceled'
        : 'error';
  const hasError =
    Boolean(detail.error_class) ||
    Boolean(detail.error_message) ||
    hasJsonContent(upstreamError) ||
    detail.status === 'error';
  const keyPrefix =
    detail.key_name && detail.key_prefix && detail.key_name !== detail.key_prefix
      ? detail.key_prefix
      : '';
  const uniqueStrings = (values: Array<string | null | undefined>): string => {
    const unique = Array.from(
      new Set(values.filter((value): value is string => Boolean(value)))
    );
    return unique.length > 0 ? unique.join(' / ') : '—';
  };
  const pricingCurrencies = uniqueStrings(
    detail.items.map((item) => item.pricing_currency)
  );
  const pricingDiscounts = uniqueStrings(
    detail.items.map((item) =>
      formatSaleDiscount(item.group_multiplier_bp, item.sale_discount_source)
    )
  );
  const hasTimeRule =
    Boolean(detail.has_time_schedule) ||
    detail.items.some(
      (item) =>
        Boolean(item.time_rule_key) || item.time_multiplier_bp !== 10000
    );
  const matchedTimeRules = detail.items
    .filter((item) => Boolean(item.time_rule_key))
    .map(
      (item) =>
        `${item.time_rule_key} · ${formatMultiplierBp(item.time_multiplier_bp)}`
    );
  const pricingTimeRules = hasTimeRule
    ? matchedTimeRules.length > 0
      ? uniqueStrings(matchedTimeRules)
      : `其他时段 · ${formatMultiplierBp(detail.items[0]?.time_multiplier_bp ?? 10000)}`
    : '';
  const channelDiscounts = uniqueStrings(
    detail.items.length > 0
      ? detail.items.map((item) =>
          formatMultiplierBp(
            item.channel_discount_bp ?? detail.channel_discount_bp ?? undefined
          )
        )
      : [formatMultiplierBp(detail.channel_discount_bp ?? undefined)]
  );
  const hasFxRate = detail.items.some(
    (item) => Boolean(item.pricing_currency) && item.pricing_currency !== 'CNY'
  );
  const itemTableColumns = hasFxRate
    ? itemColumns
    : (itemColumns ?? []).filter((column) => column.key !== 'fx_rate');
  const pricingFxRates = hasFxRate
    ? uniqueStrings(
        detail.items.map(
          (item) =>
            `${item.pricing_currency}→CNY 生效 ${formatRate(item.fx_effective_rate)}（市场 ${formatRate(item.fx_market_rate)}，加价 ${item.fx_markup_bp} bp）`
        )
      )
    : '';
  const upstreamKeys = uniqueStrings(
    detail.items.map(
      (item) =>
        item.channel_key_label ||
        (item.channel_key_id ? item.channel_key_id.slice(0, 8) : '')
    )
  );
  const pricingGroups = groupPricingItems(detail.items);
  const hasPricingGroup = (groupKey: string): boolean =>
    pricingGroups.some((group) => group.key === groupKey);
  const tokenHintParts: string[] = [];
  if (hasPricingGroup('cache_hit')) {
    tokenHintParts.push(
      `缓存命中 ${formatInteger(detail.cached_input_tokens)}`
    );
  }
  if (
    hasPricingGroup('cache_write_m') ||
    hasPricingGroup('cache_write_h') ||
    hasPricingGroup('cache_write_other')
  ) {
    tokenHintParts.push(
      `缓存写入 ${formatInteger(detail.cache_write_tokens)}`
    );
  }
  const tokenHint = tokenHintParts.join(' · ');
  const itemQuantity = (groupKey: string): number | null => {
    const group = pricingGroups.find((candidate) => candidate.key === groupKey);
    if (!group || group.items.length === 0) {
      return null;
    }
    let sawQuantity = false;
    let totalMicro = 0;
    for (const item of group.items) {
      if (
        typeof item.quantity_micro === 'number' &&
        Number.isFinite(item.quantity_micro)
      ) {
        sawQuantity = true;
        totalMicro += item.quantity_micro;
      }
    }
    return sawQuantity ? Math.round(totalMicro / 1_000_000) : null;
  };
  const cacheTierValue = (groupKey: 'cache_write_m' | 'cache_write_h'): string => {
    const quantity = itemQuantity(groupKey);
    if (quantity !== null) {
      return formatInteger(quantity);
    }
    const tiers = ['cache_write_m', 'cache_write_h'].filter(hasPricingGroup);
    return tiers.length === 1 && tiers[0] === groupKey
      ? formatInteger(detail.cache_write_tokens)
      : '—';
  };
  const renderPricingValues = (groupKey: string): ReactNode => {
    const group = pricingGroups.find((candidate) => candidate.key === groupKey);
    if (!group || group.items.length === 0) {
      return '—';
    }
    return (
      <span className="usage-detail-price-stack">
        {group.items.map((item, index) => (
          <span key={`${item.item_code}-${index}`}>
            {item.pricing_currency ? `${item.pricing_currency} ` : ''}
            {formatMicroAmount(item.unit_price_micro)} /{' '}
            {formatInteger(item.per_units)} {item.unit}
          </span>
        ))}
      </span>
    );
  };
  const metricCells = [
    {
      groupKey: 'input',
      label: '输入',
      value: formatInteger(detail.prompt_tokens)
    },
    {
      groupKey: 'cache_hit',
      label: '缓存命中',
      value: formatInteger(detail.cached_input_tokens)
    },
    {
      groupKey: 'cache_write_m',
      label: '缓存写入(min)',
      value: cacheTierValue('cache_write_m')
    },
    {
      groupKey: 'cache_write_h',
      label: '缓存写入(hour)',
      value: cacheTierValue('cache_write_h')
    },
    {
      groupKey: 'cache_write_other',
      label: '缓存写入',
      value: formatInteger(detail.cache_write_tokens)
    },
    {
      groupKey: 'output',
      label: '输出',
      value: formatInteger(detail.completion_tokens)
    }
  ].filter((cell) => hasPricingGroup(cell.groupKey));
  const leftPostRows = [
    {
      key: 'total',
      label: '总 Token',
      value: formatInteger(detail.total_tokens)
    },
    {
      key: 'metering',
      label: '计量',
      value: detail.estimated ? '估算' : '渠道返回'
    },
    {
      key: 'cost',
      label: '实际费用',
      value: formatMoney(detail.cost_micro, detail.currency)
    },
    {
      key: 'upstream_cost',
      label: '上游成本',
      value: formatMoney(detail.upstream_cost_micro, detail.currency)
    },
    {
      key: 'discount',
      label: '生效折扣',
      value: formatSaleDiscount(
        detail.sale_discount_bp,
        detail.sale_discount_source
      )
    }
  ];
  const rightPostRows = [
    {
      key: 'currency',
      label: '定价币种',
      value: pricingCurrencies
    },
    {
      key: 'sale_discount',
      label: '售价折扣',
      value: pricingDiscounts
    },
    ...(hasTimeRule
      ? [
          {
            key: 'time_rule',
            label: '时间规则',
            value: pricingTimeRules
          }
        ]
      : []),
    {
      key: 'channel_discount',
      label: '渠道成本折扣',
      value: channelDiscounts
    },
    ...(hasFxRate ? [{ key: 'fx', label: '汇率', value: pricingFxRates }] : [])
  ];
  const postCount = Math.max(leftPostRows.length, rightPostRows.length);
  const pairedPostRows: PairedRow[] = Array.from(
    { length: postCount },
    (_, index) => {
      const left = leftPostRows[index];
      const right = rightPostRows[index];
      return {
        key: left?.key ?? right?.key ?? `post-${index}`,
        leftLabel: left?.label ?? '',
        leftValue: left?.value ?? '',
        rightLabel: right?.label ?? '',
        rightValue: right?.value ?? ''
      };
    }
  );
  const pairedRows: PairedRow[] = [
    ...metricCells.map((cell) => ({
      key: cell.groupKey,
      leftLabel: cell.label,
      leftValue: cell.value,
      rightLabel: cell.label,
      rightValue: renderPricingValues(cell.groupKey)
    })),
    ...pairedPostRows,
    ...pricingGroups
      .filter(
        (group) =>
          ![
            'input',
            'cache_hit',
            'cache_write_m',
            'cache_write_h',
            'cache_write_other',
            'output'
          ].includes(group.key)
      )
      .map((group) => ({
        key: `extra-${group.key}`,
        leftLabel: group.key === 'other' ? '其他费用' : group.label,
        leftValue: '—',
        rightLabel: group.label,
        rightValue: renderPricingValues(group.key)
      }))
  ];

  return (
    <div className="usage-detail">
      <section className="usage-detail-status">
        <div className="usage-detail-status__main">
          <span
            className={`usage-detail-status__badge usage-detail-status__badge--${statusTone}`}
          >
            <i className="usage-detail-status__dot" />
            {detail.http_status !== null
              ? `HTTP ${detail.http_status}`
              : statusMeta.label}
          </span>
          <span className="usage-detail-status__label">
            {statusMeta.label}
          </span>
        </div>
        <span className="usage-detail-status__time">
          {formatDateTime(detail.created_at)}
        </span>
        <div className="usage-detail-status__tags">
          <span className="usage-detail-pill">{protocolTag}</span>
          <span className="usage-detail-pill usage-detail-pill--stream">
            {stream ? '流式' : '非流式'}
          </span>
          {detail.estimated ? (
            <span className="usage-detail-pill usage-detail-pill--warn">
              预估
            </span>
          ) : null}
        </div>
      </section>

      <section className="usage-detail-metrics">
        <MetricCard
          label="总耗时"
          value={formatDuration(detail.duration_ms)}
        />
        <MetricCard
          label="首字"
          value={formatDuration(detail.ttft_ms)}
          hint={
            outputTps !== null ? `${formatRate(outputTps)} tok/s` : undefined
          }
        />
        <MetricCard
          label="排队耗时"
          value={formatDuration(detail.queue_ms)}
          hint={
            detail.upstream_ttft_ms !== null
              ? `上游首字 ${formatDuration(detail.upstream_ttft_ms)}`
              : undefined
          }
        />
        <MetricCard
          wide
          label="Token 入 / 出"
          value={`${formatInteger(detail.prompt_tokens)} / ${formatInteger(
            detail.completion_tokens
          )}`}
          hint={tokenHint || undefined}
        />
        {canFinancial && (
          <MetricCard
            wide
            label="费用"
            value={formatMoney(detail.cost_micro, detail.currency)}
            hint={`上游成本 ${formatMoney(
              detail.upstream_cost_micro,
              detail.currency
            )} · ${formatSaleDiscount(
              detail.sale_discount_bp,
              detail.sale_discount_source
            )}`}
          />
        )}
      </section>

      {timingSegments.length > 0 ? (
        <section className="usage-detail-timeline" aria-label="耗时分布">
          <div className="usage-detail-timeline__bar">
            {timingSegments.map((segment) => (
              <span
                key={segment.key}
                className={`usage-detail-timeline__segment usage-detail-timeline__segment--${segment.key}`}
                style={{
                  width: `${(segment.ms / totalDuration) * 100}%`
                }}
              />
            ))}
          </div>
          <div className="usage-detail-timeline__legend">
            {timingSegments.map((segment) => (
              <span key={segment.key} className="usage-detail-timeline__item">
                <i
                  className={`usage-detail-timeline__dot usage-detail-timeline__dot--${segment.key}`}
                />
                {segment.label} {formatDuration(segment.ms)}
              </span>
            ))}
          </div>
        </section>
      ) : null}

      {hasError ? (
        <UsageErrorPanel
          errorClass={detail.error_class}
          httpStatus={detail.http_status}
          message={detail.error_message}
          upstreamError={upstreamError}
          emptyMessage={
            detail.status === 'canceled'
              ? '请求已取消，未返回错误信息。'
              : '请求失败，暂未返回错误信息。'
          }
        />
      ) : null}

      <div className="usage-detail-columns">
        <div className="usage-detail-column">
          <DetailSection title="调用方">
            <DetailRow label="租户">{detail.tenant_name || '—'}</DetailRow>
            <DetailRow label="API Key">
              <span className="usage-detail-key">
                <KeyLabel item={detail} />
                {keyPrefix ? (
                  <span className="usage-detail-sub">{keyPrefix}</span>
                ) : null}
              </span>
            </DetailRow>
            <DetailRow label="来源 IP" mono>
              {detail.client_ip || '—'}
            </DetailRow>
            <DetailRow label="User-Agent">
              <span className="usage-meta-wrap">
                {detail.user_agent || '—'}
              </span>
            </DetailRow>
            <DetailRow label="网关节点" mono>
              {detail.gateway_node || '—'}
            </DetailRow>
            <DetailRow label="预估">
              {detail.estimated ? '是' : '否'}
            </DetailRow>
          </DetailSection>
        </div>

        <div className="usage-detail-column">
          <DetailSection title="模型与路由">
            <DetailRow label="模型" mono>
              <span className="usage-detail-inline">
                {detail.model || '—'}
                <CopyButton value={detail.model} />
              </span>
            </DetailRow>
            <DetailRow label="请求路径" mono>
              {endpoint}
            </DetailRow>
            <DetailRow label="上游模型" mono>
              {detail.upstream_model || '—'}
            </DetailRow>
            <DetailRow label="入口协议" mono>
              {detail.entry_protocol || '—'}
            </DetailRow>
            <DetailRow label="上游协议" mono>
              {detail.protocol || '—'}
            </DetailRow>
            {droppedFields.length > 0 ? (
              <DetailRow label="已忽略字段">
                <UsageDroppedFields fields={droppedFields} />
              </DetailRow>
            ) : null}
            <DetailRow label="渠道">
              {detail.channel_name || '—'}
            </DetailRow>
            <DetailRow label="供应商">
              {providerName || detail.provider_code || '—'}
            </DetailRow>
            <DetailRow label="上游 Key" mono>
              {upstreamKeys}
            </DetailRow>
          </DetailSection>
        </div>
      </div>

      {canFinancial ? (
        <PairedDetailSection
          leftTitle="Token 与费用"
          rightTitle="计费参数"
          rows={pairedRows}
        />
      ) : (
        <DetailSection title="Token 与用量">
          {metricCells.map((cell) => (
            <DetailRow key={cell.groupKey} label={cell.label}>
              {cell.value}
            </DetailRow>
          ))}
          {leftPostRows
            .filter((row) => row.key === 'total' || row.key === 'metering')
            .map((row) => (
              <DetailRow key={row.key} label={row.label}>
                {row.value}
              </DetailRow>
            ))}
        </DetailSection>
      )}

      <div className="usage-detail-columns">
        <div className="usage-detail-column">
          <DetailSection title="链路追踪">
            <DetailRow label="请求 ID" mono>
              <span className="usage-detail-inline">
                {detail.request_id}
                <CopyButton value={detail.request_id} />
              </span>
            </DetailRow>
            <DetailRow label="Trace ID" mono>
              {detail.trace_id || '—'}
            </DetailRow>
            <DetailRow label="上游请求 ID" mono>
              {detail.upstream_request_id || '—'}
            </DetailRow>
            <DetailRow label="模型版本" mono>
              {detail.model_version || '—'}
            </DetailRow>
            <DetailRow label="版本 ID" mono>
              {detail.version_id || '—'}
            </DetailRow>
            <DetailRow label="配置版本" mono>
              {detail.config_revision ?? '—'}
            </DetailRow>
          </DetailSection>
        </div>

        <div className="usage-detail-column">
          <DetailSection title="耗时">
            <DetailRow label="排队">
              {formatDuration(detail.queue_ms)}
            </DetailRow>
            <DetailRow label="首字">
              {formatDuration(detail.ttft_ms)}
            </DetailRow>
            <DetailRow label="上游首字">
              {formatDuration(detail.upstream_ttft_ms)}
            </DetailRow>
            <DetailRow label="总耗时">
              {formatDuration(detail.duration_ms)}
            </DetailRow>
            <DetailRow label="上游耗时">
              {formatDuration(upstreamDuration)}
            </DetailRow>
            <DetailRow label="输出速度">
              {outputTps !== null
                ? `${formatRate(outputTps)} tok/s`
                : '—'}
            </DetailRow>
            <DetailRow label="尝试次数">{detail.attempt_count}</DetailRow>
            <DetailRow label="流式">{stream ? '是' : '否'}</DetailRow>
          </DetailSection>
        </div>
      </div>

      {canFinancial && (
        <>
          <h3 className="usage-drawer__section-title">关联账本流水</h3>
          <Table<UsageLedgerItem>
            rowKey="id"
            size="small"
            pagination={false}
            dataSource={detail.ledger ?? []}
            locale={{ emptyText: '暂无关联账本流水' }}
            columns={[
              { title: '类型', dataIndex: 'kind', key: 'kind', width: 90 },
              {
                title: '金额',
                dataIndex: 'amount',
                key: 'amount',
                align: 'right',
                render: (value: number) => formatMicroAmount(value)
              },
              {
                title: '变动后余额',
                dataIndex: 'balance_after',
                key: 'balance_after',
                align: 'right',
                render: (value: number) => formatMicroAmount(value)
              },
              {
                title: '幂等键',
                dataIndex: 'idempotency_key',
                key: 'idempotency_key',
                ellipsis: true
              },
              { title: '备注', dataIndex: 'note', key: 'note', ellipsis: true },
              {
                title: '时间',
                dataIndex: 'created_at',
                key: 'created_at',
                width: 170,
                render: (value: string) => formatDateTime(value)
              }
            ]}
          />
          <h3 className="usage-drawer__section-title">关联审计记录</h3>
          <Table<UsageAuditItem>
            rowKey="id"
            size="small"
            pagination={false}
            dataSource={detail.audit ?? []}
            locale={{ emptyText: '暂无关联审计记录' }}
            columns={[
              { title: '动作', dataIndex: 'action', key: 'action' },
              {
                title: '操作者',
                key: 'actor',
                render: (_, row) =>
                  `${row.actor_type ?? '—'}${
                    row.actor_id ? ` · ${row.actor_id}` : ''
                  }`
              },
              {
                title: '目标',
                key: 'target',
                render: (_, row) =>
                  `${row.target_type ?? '—'}${
                    row.target_id ? ` · ${row.target_id}` : ''
                  }`
              },
              {
                title: '详情',
                dataIndex: 'detail',
                key: 'detail',
                ellipsis: true,
                render: (value: unknown) => renderJson(value)
              },
              {
                title: '时间',
                dataIndex: 'created_at',
                key: 'created_at',
                width: 170,
                render: (value: string) => formatDateTime(value)
              }
            ]}
          />

          <h3 className="usage-drawer__section-title">扣费明细</h3>
          <Table<UsageRequestItemDetail>
            rowKey={(record) =>
              `${record.item_code}-${record.created_at}-${record.quantity_micro}-${record.amount_cny_micro}`
            }
            size="small"
            columns={itemTableColumns}
            dataSource={detail.items}
            pagination={false}
            scroll={{ x: 2600 }}
            locale={{ emptyText: '暂无扣费明细' }}
          />
        </>
      )}

      <h3 className="usage-drawer__section-title">上游尝试</h3>
      <Table<UsageAttemptItem>
        rowKey="attempt_index"
        size="small"
        columns={
          canFinancial
            ? attemptColumns
            : attemptColumns.filter((column) => column.key !== 'cost_micro')
        }
        dataSource={detail.attempts}
        pagination={false}
        scroll={{ x: canFinancial ? 1560 : 1400 }}
        locale={{ emptyText: '暂无上游尝试' }}
      />

      <details className="usage-detail-raw">
        <summary>
          {canFinancial
            ? '原始数据（价格快照 / 原始用量 / 请求性能）'
            : '原始数据（原始用量 / 请求性能）'}
        </summary>
        <div className="usage-detail-raw__grid">
          {canFinancial && (
            <div>
              <span className="usage-detail-raw__label">价格快照</span>
              <pre className="usage-json">
                {renderJson(detail.price_snapshot)}
              </pre>
            </div>
          )}
          <div>
            <span className="usage-detail-raw__label">原始用量</span>
            <pre className="usage-json">{renderJson(detail.raw_usage)}</pre>
          </div>
          <div>
            <span className="usage-detail-raw__label">请求性能</span>
            <pre className="usage-json">{renderJson(detail.perf)}</pre>
          </div>
        </div>
      </details>
    </div>
  );
};

export function RequestDetailDrawer({
  requestId,
  onClose
}: RequestDetailDrawerProps) {
  const detailQuery = useQuery({
    queryKey: ['usage-request', requestId],
    queryFn: () => getUsageRequest(requestId ?? ''),
    enabled: requestId !== null
  });

  const detailError = detailQuery.isError
    ? describeApiError(detailQuery.error, '加载请求详情失败')
    : null;

  return (
    <Drawer
      open={requestId !== null}
      title={
        <div className="usage-detail-title">
          <div className="usage-detail-title__name">调用详情</div>
          <div className="usage-detail-title__id">
            <span>{requestId ?? '—'}</span>
            {requestId ? <CopyButton value={requestId} /> : null}
          </div>
        </div>
      }
      width={920}
      onClose={onClose}
      footer={
        <div className="usage-detail-footer">
          <button type="button" className="usage-detail-close" onClick={onClose}>
            关闭
          </button>
        </div>
      }
      destroyOnHidden
    >
      {detailError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={detailError.message}
          description={detailError.description}
        />
      )}
      {detailQuery.data && <DetailBody detail={detailQuery.data} />}
    </Drawer>
  );
}
