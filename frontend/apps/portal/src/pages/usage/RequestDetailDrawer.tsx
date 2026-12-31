import { useState, type ReactNode } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Alert, Drawer } from 'antd';
import { UsageDroppedFields, UsageErrorPanel } from '@model-ferry/shared-ui';
import { getUsageRequest, type UsageRequestDetail } from '../../api/usage';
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

const formatMoney = (
  micro: number,
  currency: string | null | undefined
): string => {
  const amount = formatMicroAmount(micro);
  if (currency === 'CNY') {
    return `¥${amount}`;
  }
  if (currency === 'USD') {
    return `$${amount}`;
  }
  return currency ? `${currency} ${amount}` : amount;
};

const formatTps = (value: number | null | undefined): string => {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return '—';
  }
  return `${value
    .toFixed(6)
    .replace(/0+$/, '')
    .replace(/\.$/, '')} tok/s`;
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
      void navigator.clipboard
        .writeText(value)
        .then(finish)
        .catch(() => undefined);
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
  const statusMeta = STATUS_META[detail.status];
  const hasProblem =
    detail.status !== 'success' ||
    Boolean(detail.error_class) ||
    Boolean(detail.error_message);
  const pricingItems = detail.items ?? [];
  const stream = pricingItems.some((item) => item.stream);
  const outputTps =
    pricingItems.find((item) => item.output_tps !== null && item.output_tps !== undefined)
      ?.output_tps ?? null;
  const endpoint = detail.entry_protocol
    ? (REQUEST_PATHS[detail.entry_protocol] ?? detail.entry_protocol)
    : '—';
  const protocolTag = detail.entry_protocol
    ? (PROTOCOL_LABELS[detail.entry_protocol] ?? detail.entry_protocol)
    : null;
  const droppedFields = detail.dropped_fields ?? [];
  const statusTone =
    detail.status === 'success'
      ? 'success'
      : detail.status === 'canceled'
        ? 'canceled'
        : 'error';
  const timingSegments = buildTimingSegments(detail);
  const totalDuration = detail.duration_ms > 0 ? detail.duration_ms : 0;
  const pricingCurrencies = Array.from(
    new Set(
      pricingItems
        .map((item) => item.pricing_currency)
        .filter((value): value is string => Boolean(value))
    )
  );
  const pricingCurrencyText =
    pricingCurrencies.length > 0
      ? pricingCurrencies.join(' / ')
      : detail.currency || '—';
  const pricingGroups = groupPricingItems(pricingItems);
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
  const hasTimeRule =
    Boolean(detail.has_time_schedule) ||
    pricingItems.some(
      (item) =>
        Boolean(item.time_rule_key) || item.time_multiplier_bp !== 10000
    );
  const matchedTimeRules = pricingItems
    .filter((item) => Boolean(item.time_rule_key))
    .map(
      (item) =>
        `${item.time_rule_key} · ${formatMultiplierBp(item.time_multiplier_bp)}`
    );
  const timeRuleText = hasTimeRule
    ? matchedTimeRules.length > 0
      ? Array.from(new Set(matchedTimeRules)).join(' / ')
      : `其他时段 · ${formatMultiplierBp(pricingItems[0]?.time_multiplier_bp ?? 10000)}`
    : '';
  const hasFxRate =
    pricingItems.some(
      (item) => Boolean(item.pricing_currency) && item.pricing_currency !== 'CNY'
    ) ||
    Boolean(detail.pricing_currency && detail.pricing_currency !== 'CNY');
  const fxItem = pricingItems.find(
    (item) => Boolean(item.pricing_currency) && item.pricing_currency !== 'CNY'
  );
  const fxCurrency =
    fxItem?.pricing_currency ?? detail.pricing_currency ?? 'USD';
  const fxEffective =
    fxItem?.fx_effective_rate ?? detail.fx_effective_rate ?? null;
  const fxMarket = fxItem?.fx_market_rate ?? detail.fx_market_rate ?? null;
  const fxMarkup = fxItem?.fx_markup_bp ?? detail.fx_markup_bp ?? null;
  const fxRateText = hasFxRate
    ? `${fxCurrency}→CNY 生效 ${formatRate(fxEffective)}（市场 ${formatRate(
        fxMarket
      )}，加价 ${fxMarkup ?? 0} bp）`
    : '';
  const renderPricingValues = (groupKey: string): ReactNode => {
    const group = pricingGroups.find((candidate) => candidate.key === groupKey);
    if (!group || group.items.length === 0) {
      return '—';
    }
    return (
      <span className="usage-detail-price-stack">
        {group.items.map((item, index) => (
          <span key={`${item.item_code}-${index}`}>
            {item.pricing_currency
              ? `${item.pricing_currency} `
              : ''}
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
      label: '消费金额',
      value: formatMoney(detail.cost_micro, detail.currency)
    }
  ];
  const rightPostRows = [
    {
      key: 'currency',
      label: '定价币种',
      value: pricingCurrencyText
    },
    {
      key: 'sale_discount',
      label: '生效折扣',
      value: formatSaleDiscount(
        detail.sale_discount_bp,
        detail.sale_discount_source
      )
    },
    ...(hasTimeRule
      ? [
          {
            key: 'time_rule',
            label: '时间规则',
            value: timeRuleText
          }
        ]
      : []),
    ...(hasFxRate ? [{ key: 'fx', label: '汇率', value: fxRateText }] : [])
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
          {protocolTag ? (
            <span className="usage-detail-pill">{protocolTag}</span>
          ) : null}
          {pricingItems.length > 0 ? (
            <span className="usage-detail-pill usage-detail-pill--stream">
              {stream ? '流式' : '非流式'}
            </span>
          ) : null}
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
          hint={outputTps !== null ? formatTps(outputTps) : undefined}
        />
        <MetricCard
          label="排队耗时"
          value={formatDuration(detail.queue_ms)}
        />
        <MetricCard
          wide
          label="Token 入 / 出"
          value={`${formatInteger(detail.prompt_tokens)} / ${formatInteger(
            detail.completion_tokens
          )}`}
          hint={tokenHint || undefined}
        />
        <MetricCard
          wide
          label="消费金额"
          value={formatMoney(detail.cost_micro, detail.currency)}
          hint={`生效折扣 ${formatSaleDiscount(
            detail.sale_discount_bp,
            detail.sale_discount_source
          )}`}
        />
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

      {hasProblem ? (
        <UsageErrorPanel
          errorClass={detail.error_class}
          httpStatus={detail.http_status}
          message={detail.error_message}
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
            <DetailRow label="API Key">
              <KeyLabel item={detail} />
            </DetailRow>
            <DetailRow label="来源 IP" mono>
              {detail.client_ip || '—'}
            </DetailRow>
            <DetailRow label="User-Agent">
              <span className="usage-meta-wrap">
                {detail.user_agent || '—'}
              </span>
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
            <DetailRow label="入口协议" mono>
              {detail.entry_protocol || '—'}
            </DetailRow>
            {droppedFields.length > 0 ? (
              <DetailRow label="已忽略字段">
                <UsageDroppedFields fields={droppedFields} />
              </DetailRow>
            ) : null}
          </DetailSection>
        </div>
      </div>

      <PairedDetailSection
        leftTitle="Token 与费用"
        rightTitle="计费"
        rows={pairedRows}
      />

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
            <DetailRow label="模型版本" mono>
              {detail.model_version || '—'}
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
            <DetailRow label="总耗时">
              {formatDuration(detail.duration_ms)}
            </DetailRow>
            <DetailRow label="输出速度">
              {formatTps(outputTps)}
            </DetailRow>
            <DetailRow label="尝试次数">{detail.attempt_count}</DetailRow>
            <DetailRow label="流式">
              {pricingItems.length > 0 ? (stream ? '是' : '否') : '—'}
            </DetailRow>
          </DetailSection>
        </div>
      </div>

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
          <button
            type="button"
            className="usage-detail-close"
            onClick={onClose}
          >
            关闭
          </button>
        </div>
      }
      destroyOnHidden
    >
      {detailError && (
        <Alert
          className="portal-error"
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
