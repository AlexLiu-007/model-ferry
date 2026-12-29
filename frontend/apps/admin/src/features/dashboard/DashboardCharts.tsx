import { useEffect, useRef, useState, type RefObject } from 'react';
import { Empty } from 'antd';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import type { UsageChannel, UsageDay } from '../../api/usage';
import {
  formatInteger,
  formatMicroAmount,
  formatSuccessRate
} from '../usage/format';

dayjs.extend(utc);

export type DashboardPeriod = 'today' | '7d' | '30d';

export interface DashboardDayPoint {
  date: string;
  requests: number;
  tokens: number;
  costMicro: number;
  upstreamCostMicro: number;
  profitMicro: number;
}

const periodDayCount = (period: DashboardPeriod): number => {
  if (period === 'today') {
    return 1;
  }
  return period === '7d' ? 7 : 30;
};

export const buildDashboardDays = (
  period: DashboardPeriod,
  days: UsageDay[]
): DashboardDayPoint[] => {
  const count = periodDayCount(period);
  const end = dayjs.utc().endOf('day');
  const start = end.subtract(count - 1, 'day').startOf('day');
  const byDate = new Map(days.map((day) => [day.date, day]));
  return Array.from({ length: count }, (_, index) => {
    const date = start.add(index, 'day').format('YYYY-MM-DD');
    const day = byDate.get(date);
    const costMicro = day?.cost_micro ?? 0;
    const upstreamCostMicro = day?.upstream_cost_micro ?? 0;
    return {
      date,
      requests: day?.requests ?? 0,
      tokens: day?.tokens ?? 0,
      costMicro,
      upstreamCostMicro,
      profitMicro: day?.profit_micro ?? costMicro - upstreamCostMicro
    };
  });
};

const trimNumber = (value: number, digits: number): string =>
  value
    .toFixed(digits)
    .replace(/0+$/, '')
    .replace(/\.$/, '');

const compactMoney = (micro: number): string => {
  const yuan = micro / 1_000_000;
  const absolute = Math.abs(yuan);
  const sign = yuan < 0 ? '-' : '';
  if (absolute === 0) {
    return '¥0';
  }
  if (absolute >= 1_000_000) {
    return `${sign}¥${trimNumber(absolute / 1_000_000, 1)}M`;
  }
  if (absolute >= 1_000) {
    return `${sign}¥${trimNumber(absolute / 1_000, 1)}k`;
  }
  if (absolute >= 1) {
    return `${sign}¥${trimNumber(absolute, 2)}`;
  }
  if (absolute >= 0.01) {
    return `${sign}¥${trimNumber(absolute, 3)}`;
  }
  return `${sign}¥${trimNumber(absolute, 6)}`;
};

const compactCount = (value: number): string => {
  const absolute = Math.abs(value);
  const sign = value < 0 ? '-' : '';
  if (absolute >= 1_000_000) {
    return `${sign}${trimNumber(absolute / 1_000_000, 1)}M`;
  }
  if (absolute >= 1_000) {
    return `${sign}${trimNumber(absolute / 1_000, 1)}k`;
  }
  return `${sign}${Math.round(absolute)}`;
};

const labelStep = (length: number): number =>
  Math.max(1, Math.ceil(length / 6));

const useChartWidth = (
  fallback: number
): [RefObject<HTMLDivElement | null>, number] => {
  const wrapRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(fallback);

  useEffect(() => {
    const element = wrapRef.current;
    if (!element) {
      return;
    }
    const update = () => {
      const next = Math.round(element.getBoundingClientRect().width);
      if (next > 0) {
        setWidth(next);
      }
    };
    update();
    if (typeof ResizeObserver === 'undefined') {
      return;
    }
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return [wrapRef, width];
};

const chartLine = (
  points: Array<{ x: number; y: number }>
): string =>
  points
    .map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x},${point.y}`)
    .join(' ');

const allZeroProfit = (points: DashboardDayPoint[]): boolean =>
  points.every(
    (point) =>
      point.costMicro === 0 &&
      point.upstreamCostMicro === 0 &&
      point.profitMicro === 0 &&
      point.requests === 0
  );

export function ProfitTrendChart({
  points
}: {
  points: DashboardDayPoint[];
}) {
  const [wrapRef, width] = useChartWidth(680);
  if (points.length === 0 || allZeroProfit(points)) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="暂无利润数据"
      />
    );
  }

  const height = 246;
  const margin = { top: 18, right: 18, bottom: 32, left: 58 };
  const plotWidth = width - margin.left - margin.right;
  const plotHeight = height - margin.top - margin.bottom;
  const values = points.flatMap((point) => [
    point.costMicro,
    point.upstreamCostMicro,
    point.profitMicro
  ]);
  const min = Math.min(0, ...values);
  const max = Math.max(1, ...values);
  const span = max - min || 1;
  const baseline = margin.top + ((max - 0) / span) * plotHeight;
  const xFor = (index: number): number =>
    points.length === 1
      ? margin.left + plotWidth / 2
      : margin.left + (index / (points.length - 1)) * plotWidth;
  const yFor = (value: number): number =>
    margin.top + ((max - value) / span) * plotHeight;
  const ticks = Array.from(
    { length: 4 },
    (_, index) => min + (span * index) / 3
  );
  const series = [
    {
      key: 'cost',
      label: '成本',
      color: '#2f6fed',
      className: 'dashboard-legend-dot--cost',
      value: (point: DashboardDayPoint) => point.costMicro
    },
    {
      key: 'upstream',
      label: '上游成本',
      color: '#f59e0b',
      className: 'dashboard-legend-dot--upstream',
      value: (point: DashboardDayPoint) => point.upstreamCostMicro
    },
    {
      key: 'profit',
      label: '毛利',
      color: '#18a66a',
      className: 'dashboard-legend-dot--profit',
      value: (point: DashboardDayPoint) => point.profitMicro
    }
  ];
  const step = labelStep(points.length);
  const showDots = points.length <= 14;

  return (
    <div className="dashboard-chart-wrap" ref={wrapRef}>
      <div className="dashboard-chart-legend">
        {series.map((item) => (
          <span key={item.key} className="dashboard-chart-legend__item">
            <i className={`dashboard-legend-dot ${item.className}`} />
            {item.label}
          </span>
        ))}
      </div>
      <svg
        className="dashboard-chart-svg"
        viewBox={`0 0 ${width} ${height}`}
        width={width}
        height={height}
        role="img"
        aria-label="利润趋势折线图"
      >
        {ticks.map((tick) => {
          const y = yFor(tick);
          return (
            <g key={tick}>
              <line
                x1={margin.left}
                x2={width - margin.right}
                y1={y}
                y2={y}
                className="dashboard-chart-grid"
              />
              <text
                x={margin.left - 8}
                y={y + 4}
                textAnchor="end"
                className="dashboard-chart-axis-label"
              >
                {compactMoney(tick)}
              </text>
            </g>
          );
        })}
        {min < 0 && (
          <line
            x1={margin.left}
            x2={width - margin.right}
            y1={baseline}
            y2={baseline}
            className="dashboard-chart-zero-line"
          />
        )}
        {series.map((item) => {
          const linePoints = points.map((point, index) => ({
            x: xFor(index),
            y: yFor(item.value(point))
          }));
          const last = linePoints[linePoints.length - 1];
          const lastPoint = points[points.length - 1];
          return (
            <g key={item.key}>
              <path
                d={chartLine(linePoints)}
                fill="none"
                stroke={item.color}
                strokeWidth={2.2}
                strokeLinecap="round"
                strokeLinejoin="round"
                className="dashboard-chart-line"
              />
              {(showDots || points.length === 1) &&
                linePoints.map((point, index) => (
                  <circle
                    key={`${item.key}-${points[index].date}`}
                    cx={point.x}
                    cy={point.y}
                    r={2.7}
                    fill="#ffffff"
                    stroke={item.color}
                    strokeWidth={1.8}
                  >
                    <title>
                      {`${points[index].date} ${item.label} ${formatMicroAmount(item.value(points[index]))}`}
                    </title>
                  </circle>
                ))}
              {!showDots && last && (
                <circle
                  cx={last.x}
                  cy={last.y}
                  r={3.2}
                  fill="#ffffff"
                  stroke={item.color}
                  strokeWidth={2}
                >
                  <title>
                    {`${lastPoint.date} ${item.label} ${formatMicroAmount(item.value(lastPoint))}`}
                  </title>
                </circle>
              )}
            </g>
          );
        })}
        {points.map((point, index) =>
          index % step === 0 || index === points.length - 1 ? (
            <text
              key={point.date}
              x={xFor(index)}
              y={height - 8}
              textAnchor="middle"
              className="dashboard-chart-axis-label"
            >
              {point.date.slice(5)}
            </text>
          ) : null
        )}
      </svg>
    </div>
  );
}

export function RequestTrendChart({
  points
}: {
  points: DashboardDayPoint[];
}) {
  const [wrapRef, width] = useChartWidth(720);
  if (points.length === 0 || points.every((point) => point.requests === 0)) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="暂无请求趋势数据"
      />
    );
  }

  const height = 246;
  const margin = { top: 18, right: 12, bottom: 32, left: 42 };
  const plotWidth = width - margin.left - margin.right;
  const plotHeight = height - margin.top - margin.bottom;
  const max = Math.max(...points.map((point) => point.requests), 1);
  const ticks = [0, max / 2, max];
  const step = labelStep(points.length);
  const slot = plotWidth / points.length;
  const barWidth = Math.min(24, Math.max(4, slot * 0.58));
  const yFor = (value: number): number =>
    margin.top + plotHeight - (value / max) * plotHeight;

  return (
    <div className="dashboard-chart-wrap" ref={wrapRef}>
      <svg
        className="dashboard-chart-svg"
        viewBox={`0 0 ${width} ${height}`}
        width={width}
        height={height}
        role="img"
        aria-label="每日请求数柱状图"
      >
        {ticks.map((tick) => {
          const y = yFor(tick);
          return (
            <g key={tick}>
              <line
                x1={margin.left}
                x2={width - margin.right}
                y1={y}
                y2={y}
                className="dashboard-chart-grid"
              />
              <text
                x={margin.left - 8}
                y={y + 4}
                textAnchor="end"
                className="dashboard-chart-axis-label"
              >
                {compactCount(tick)}
              </text>
            </g>
          );
        })}
        {points.map((point, index) => {
          const x = margin.left + slot * index + (slot - barWidth) / 2;
          const y = yFor(point.requests);
          const barHeight = Math.max(0, margin.top + plotHeight - y);
          return (
            <g key={point.date}>
              <rect
                x={x}
                y={y}
                width={barWidth}
                height={barHeight}
                rx={Math.min(3, barWidth / 2)}
                className="dashboard-chart-bar"
              >
                <title>
                  {`${point.date} 请求数 ${formatInteger(point.requests)}`}
                </title>
              </rect>
              {(index % step === 0 || index === points.length - 1) && (
                <text
                  x={margin.left + slot * (index + 0.5)}
                  y={height - 8}
                  textAnchor="middle"
                  className="dashboard-chart-axis-label"
                >
                  {point.date.slice(5)}
                </text>
              )}
            </g>
          );
        })}
      </svg>
    </div>
  );
}

export function ChannelTtftChart({
  channels
}: {
  channels: UsageChannel[];
}) {
  const items = channels
    .filter(
      (channel): channel is UsageChannel & { avg_ttft_ms: number } =>
        channel.avg_ttft_ms !== null && channel.avg_ttft_ms > 0
    )
    .sort((left, right) => right.avg_ttft_ms - left.avg_ttft_ms)
    .slice(0, 6);
  if (items.length === 0) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="暂无渠道 TTFT 数据"
      />
    );
  }
  const max = Math.max(...items.map((item) => item.avg_ttft_ms), 1);
  return (
    <div
      className="dashboard-channel-chart"
      role="img"
      aria-label="渠道 TTFT 延迟条形图"
    >
      {items.map((channel, index) => {
        const successRate =
          channel.requests > 0 ? channel.success_count / channel.requests : 0;
        const key = `${channel.channel_id ?? 'none'}-${channel.channel_name}-${index}`;
        return (
          <div className="dashboard-channel-chart__row" key={key}>
            <div className="dashboard-channel-chart__head">
              <span
                className="dashboard-channel-chart__name"
                title={channel.channel_name}
              >
                {channel.channel_name}
              </span>
              <span className="dashboard-channel-chart__value">
                {channel.avg_ttft_ms} ms
              </span>
            </div>
            <div className="dashboard-channel-chart__track">
              <div
                className="dashboard-channel-chart__bar dashboard-channel-chart__bar--ttft"
                style={{
                  width: `${Math.max(3, (channel.avg_ttft_ms / max) * 100)}%`
                }}
              />
            </div>
            <div className="dashboard-channel-chart__meta">
              请求 {formatInteger(channel.requests)} · 成功率{' '}
              {formatSuccessRate(successRate)}
            </div>
          </div>
        );
      })}
      <div className="dashboard-channel-chart__axis">
        <span>0 ms</span>
        <span>最大 {max} ms</span>
      </div>
    </div>
  );
}

export function ChannelProfitChart({
  channels
}: {
  channels: UsageChannel[];
}) {
  const items = [...channels]
    .sort((left, right) => right.profit_micro - left.profit_micro)
    .slice(0, 6);
  if (items.length === 0) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="暂无渠道利润数据"
      />
    );
  }
  const maxAbs = Math.max(
    ...items.map((item) => Math.abs(item.profit_micro)),
    1
  );
  return (
    <div
      className="dashboard-channel-chart"
      role="img"
      aria-label="渠道利润贡献条形图"
    >
      {items.map((channel, index) => {
        const positive = channel.profit_micro >= 0;
        const key = `${channel.channel_id ?? 'none'}-${channel.channel_name}-${index}`;
        return (
          <div className="dashboard-channel-chart__row" key={key}>
            <div className="dashboard-channel-chart__head">
              <span
                className="dashboard-channel-chart__name"
                title={channel.channel_name}
              >
                {channel.channel_name}
              </span>
              <span
                className={`dashboard-channel-chart__value ${
                  positive
                    ? 'dashboard-channel-chart__value--positive'
                    : 'dashboard-channel-chart__value--negative'
                }`}
              >
                {formatMicroAmount(channel.profit_micro)}
              </span>
            </div>
            <div className="dashboard-channel-chart__track">
              <div
                className={`dashboard-channel-chart__bar ${
                  positive
                    ? 'dashboard-channel-chart__bar--profit'
                    : 'dashboard-channel-chart__bar--loss'
                }`}
                style={{
                  width: `${Math.max(
                    3,
                    (Math.abs(channel.profit_micro) / maxAbs) * 100
                  )}%`
                }}
              />
            </div>
            <div className="dashboard-channel-chart__meta">
              请求 {formatInteger(channel.requests)} · 成本{' '}
              {formatMicroAmount(channel.cost_micro)} · 上游{' '}
              {formatMicroAmount(channel.upstream_cost_micro)}
            </div>
          </div>
        );
      })}
      <div className="dashboard-channel-chart__axis">
        <span>渠道毛利</span>
        <span>最大 {formatMicroAmount(maxAbs)}</span>
      </div>
    </div>
  );
}
