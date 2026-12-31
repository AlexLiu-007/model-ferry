import { formatMoney } from '@model-ferry/shared-utils';
import type { UsageDay, UsageHour } from '../../api/usage';
import { formatCompactNumber, formatInteger } from './format';

export type UsageTrendMetric = 'requests' | 'tokens' | 'cost_micro';
export type UsageChartMode = 'daily7' | 'direct';

const CHART_WIDTH = 640;
const CHART_HEIGHT = 224;
const MARGIN = { top: 20, right: 16, bottom: 34, left: 52 };
const PLOT_WIDTH = CHART_WIDTH - MARGIN.left - MARGIN.right;
const PLOT_HEIGHT = CHART_HEIGHT - MARGIN.top - MARGIN.bottom;
const LATENCY_WIDTH = 1100;
const LATENCY_HEIGHT = 230;
const LATENCY_MARGIN = { top: 20, right: 20, bottom: 34, left: 56 };
const LATENCY_PLOT_WIDTH =
  LATENCY_WIDTH - LATENCY_MARGIN.left - LATENCY_MARGIN.right;
const LATENCY_PLOT_HEIGHT =
  LATENCY_HEIGHT - LATENCY_MARGIN.top - LATENCY_MARGIN.bottom;
const DAY_MS = 24 * 60 * 60 * 1000;
const SHANGHAI_OFFSET_MS = 8 * 60 * 60 * 1000;

const METRIC_LABELS: Record<UsageTrendMetric, string> = {
  requests: '请求数',
  tokens: 'Token 消耗',
  cost_micro: '消费金额'
};

export const aggregateMonthlyDays = (days: readonly UsageDay[]): UsageDay[] => {
  const byMonth = new Map<string, UsageDay>();
  for (const day of days) {
    const month = day.date.slice(0, 7);
    const existing = byMonth.get(month) ?? {
      date: month,
      requests: 0,
      tokens: 0,
      cost_micro: 0
    };
    existing.requests += day.requests;
    existing.tokens += day.tokens;
    existing.cost_micro += day.cost_micro;
    byMonth.set(month, existing);
  }
  return Array.from(byMonth.values()).sort((left, right) =>
    left.date.localeCompare(right.date)
  );
};

export const fillTrendDays = (
  days: readonly UsageDay[],
  count = 7
): UsageDay[] => {
  if (days.length === 0) {
    return [];
  }
  const sorted = [...days].sort((left, right) =>
    left.date.localeCompare(right.date)
  );
  const latest = sorted[sorted.length - 1].date;
  const latestMs = Date.parse(`${latest}T00:00:00Z`);
  if (!Number.isFinite(latestMs)) {
    return sorted.slice(-count);
  }
  const byDate = new Map(sorted.map((day) => [day.date, day]));
  const series: UsageDay[] = [];
  for (let offset = count - 1; offset >= 0; offset -= 1) {
    const date = new Date(latestMs - offset * DAY_MS).toISOString().slice(0, 10);
    const existing = byDate.get(date);
    series.push(
      existing ?? {
        date,
        requests: 0,
        tokens: 0,
        cost_micro: 0
      }
    );
  }
  return series;
};

const metricValue = (day: UsageDay, metric: UsageTrendMetric): number => {
  const value = day[metric];
  return Number.isFinite(value) ? Math.max(0, value) : 0;
};

const formatValue = (value: number, metric: UsageTrendMetric): string =>
  metric === 'cost_micro' ? formatMoney(value, 'CNY') : formatInteger(value);

const compactNumber = (value: number): string => {
  const absolute = Math.abs(value);
  if (absolute >= 1_000_000_000) {
    return `${(value / 1_000_000_000).toFixed(1)}B`;
  }
  if (absolute >= 1_000_000) {
    return `${(value / 1_000_000).toFixed(1)}M`;
  }
  if (absolute >= 1_000) {
    return `${(value / 1_000).toFixed(absolute >= 10_000 ? 0 : 1)}k`;
  }
  return formatInteger(value);
};

const niceMax = (value: number): number => {
  if (!Number.isFinite(value) || value <= 0) {
    return 1;
  }
  const exponent = Math.floor(Math.log10(value));
  const base = 10 ** exponent;
  const normalized = value / base;
  const multiplier =
    normalized <= 1 ? 1 : normalized <= 2 ? 2 : normalized <= 5 ? 5 : 10;
  return multiplier * base;
};

const ChartGrid = ({
  max,
  metric
}: {
  max: number;
  metric: UsageTrendMetric;
}) => (
  <g className="usage-chart-grid" aria-hidden="true">
    {[0, 0.25, 0.5, 0.75, 1].map((ratio) => {
      const tick = max * ratio;
      const y = MARGIN.top + PLOT_HEIGHT - ratio * PLOT_HEIGHT;
      return (
        <g key={tick}>
          <line
            x1={MARGIN.left}
            x2={CHART_WIDTH - MARGIN.right}
            y1={y}
            y2={y}
          />
          <text
            className="usage-chart-axis-label"
            x={MARGIN.left - 8}
            y={y + 4}
            textAnchor="end"
          >
            {metric === 'cost_micro'
              ? formatMoney(tick, 'CNY')
              : compactNumber(tick)}
          </text>
        </g>
      );
    })}
  </g>
);

const XAxisLabels = ({ days }: { days: UsageDay[] }) => {
  const stride = Math.max(1, Math.ceil(days.length / 7));
  return (
    <g aria-hidden="true">
      {days.map((day, index) => {
        if (
          days.length > 7 &&
          index !== days.length - 1 &&
          index % stride !== 0
        ) {
          return null;
        }
        const x =
          days.length > 1
            ? MARGIN.left + (index / (days.length - 1)) * PLOT_WIDTH
            : MARGIN.left + PLOT_WIDTH / 2;
        return (
          <text
            key={`${day.date}-${index}`}
            className="usage-chart-axis-label"
            x={x}
            y={CHART_HEIGHT - 10}
            textAnchor="middle"
          >
            {day.date.length <= 7 ? day.date.slice(2) : day.date.slice(5, 10)}
          </text>
        );
      })}
    </g>
  );
};

export function UsageLineChart({
  days,
  metric,
  mode = 'daily7'
}: {
  days: readonly UsageDay[];
  metric: UsageTrendMetric;
  mode?: UsageChartMode;
}) {
  const series =
    mode === 'daily7'
      ? fillTrendDays(days)
      : [...days].sort((left, right) => left.date.localeCompare(right.date));
  if (series.length === 0) {
    return null;
  }
  const values = series.map((day) => metricValue(day, metric));
  const max = niceMax(Math.max(...values, 0));
  const points = series.map((day, index) => {
    const value = metricValue(day, metric);
    const x =
      series.length > 1
        ? MARGIN.left + (index / (series.length - 1)) * PLOT_WIDTH
        : MARGIN.left + PLOT_WIDTH / 2;
    const y = MARGIN.top + PLOT_HEIGHT - (value / max) * PLOT_HEIGHT;
    return { day, value, x, y };
  });
  const singleValue = points.length === 1 ? points[0] : null;
  const linePath = singleValue
    ? `M${MARGIN.left},${singleValue.y.toFixed(1)} L${(MARGIN.left + PLOT_WIDTH).toFixed(1)},${singleValue.y.toFixed(1)}`
    : points
        .map(
          (point, index) =>
            `${index === 0 ? 'M' : 'L'}${point.x.toFixed(1)},${point.y.toFixed(1)}`
        )
        .join(' ');
  const areaPath = singleValue
    ? `M${MARGIN.left},${singleValue.y.toFixed(1)} L${(MARGIN.left + PLOT_WIDTH).toFixed(1)},${singleValue.y.toFixed(1)} L${(MARGIN.left + PLOT_WIDTH).toFixed(1)},${MARGIN.top + PLOT_HEIGHT} L${MARGIN.left},${MARGIN.top + PLOT_HEIGHT} Z`
    : `${linePath} L${points[points.length - 1].x.toFixed(1)},${MARGIN.top + PLOT_HEIGHT} L${points[0].x.toFixed(1)},${MARGIN.top + PLOT_HEIGHT} Z`;

  return (
    <svg
      className="usage-chart-svg"
      viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
      role="img"
      aria-label={`${METRIC_LABELS[metric]}折线图`}
    >
      <ChartGrid max={max} metric={metric} />
      <path className="usage-chart-area" d={areaPath} />
      <path className="usage-chart-line" d={linePath} />
      {points.map((point) => (
        <circle
          key={point.day.date}
          className="usage-chart-dot"
          cx={point.x}
          cy={point.y}
          r={4}
        >
          <title>{`${point.day.date} · ${METRIC_LABELS[metric]} ${formatValue(point.value, metric)}`}</title>
        </circle>
      ))}
      <XAxisLabels days={series} />
    </svg>
  );
}

export interface HourlyUsagePoint {
  label: string;
  requests: number;
  tokens: number;
  tpm: number;
  avgTtftMs: number | null;
}

export const buildTodayHourlyPoints = (
  hours: readonly UsageHour[],
  date: string,
  now: Date = new Date()
): HourlyUsagePoint[] => {
  const shifted = new Date(now.getTime() + SHANGHAI_OFFSET_MS);
  const currentHour = shifted.getUTCHours();
  const byHour = new Map<string, UsageHour>();
  for (const hour of hours) {
    const key = hour.hour.slice(0, 13);
    if (key) {
      byHour.set(key, hour);
    }
  }
  const points: HourlyUsagePoint[] = [];
  for (let hour = 0; hour <= currentHour; hour += 1) {
    const hourText = String(hour).padStart(2, '0');
    const found = byHour.get(`${date}T${hourText}`);
    const tokens = found?.tokens ?? 0;
    points.push({
      label: `${hourText}:00`,
      requests: found?.requests ?? 0,
      tokens,
      tpm: tokens / 60,
      avgTtftMs: found?.avg_ttft_ms ?? null
    });
  }
  return points;
};

const compactDecimal = (value: number): string => {
  const absolute = Math.abs(value);
  if (absolute > 0 && absolute < 10) {
    return String(Number(value.toFixed(2)));
  }
  return compactNumber(value);
};

const formatLatencyTick = (value: number): string => {
  if (value === 0) {
    return '0';
  }
  return value >= 1000
    ? `${(value / 1000).toFixed(1)}s`
    : `${Math.round(value)}ms`;
};

const GenericGrid = ({
  max,
  width,
  margin,
  plotHeight,
  formatTick
}: {
  max: number;
  width: number;
  margin: { top: number; right: number; bottom: number; left: number };
  plotHeight: number;
  formatTick: (value: number) => string;
}) => (
  <g className="usage-chart-grid" aria-hidden="true">
    {[0, 0.25, 0.5, 0.75, 1].map((ratio) => {
      const tick = max * ratio;
      const y = margin.top + plotHeight - ratio * plotHeight;
      return (
        <g key={ratio}>
          <line
            x1={margin.left}
            x2={width - margin.right}
            y1={y}
            y2={y}
          />
          <text
            className="usage-chart-axis-label"
            x={margin.left - 8}
            y={y + 4}
            textAnchor="end"
          >
            {formatTick(tick)}
          </text>
        </g>
      );
    })}
  </g>
);

const hourlyBarCenterX = (index: number, count: number): number =>
  MARGIN.left + (PLOT_WIDTH / count) * (index + 0.5);

const HourlyBarAxisLabels = ({
  points
}: {
  points: readonly HourlyUsagePoint[];
}) => {
  const stride = Math.max(1, Math.ceil(points.length / 8));
  return (
    <g aria-hidden="true">
      {points.map((point, index) => {
        if (
          points.length > 8 &&
          index !== points.length - 1 &&
          index % stride !== 0
        ) {
          return null;
        }
        return (
          <text
            key={`${point.label}-${index}`}
            className="usage-chart-axis-label"
            x={hourlyBarCenterX(index, points.length)}
            y={CHART_HEIGHT - 10}
            textAnchor="middle"
          >
            {point.label}
          </text>
        );
      })}
    </g>
  );
};

export function HourlyBarChart({
  points,
  metric,
  ariaLabel
}: {
  points: readonly HourlyUsagePoint[];
  metric: 'requests' | 'tpm';
  ariaLabel: string;
}) {
  if (points.length === 0) {
    return null;
  }
  const values = points.map((point) =>
    metric === 'requests'
      ? Math.max(0, Number.isFinite(point.requests) ? point.requests : 0)
      : Math.max(0, Number.isFinite(point.tpm) ? point.tpm : 0)
  );
  const max = niceMax(Math.max(...values, 0));
  const slotWidth = PLOT_WIDTH / points.length;
  const barWidth = Math.min(38, Math.max(6, slotWidth * 0.55));
  const metricLabel = metric === 'requests' ? '请求数' : 'TPM';

  return (
    <svg
      className="usage-chart-svg hourly-chart-svg"
      viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
      role="img"
      aria-label={ariaLabel}
    >
      <GenericGrid
        max={max}
        width={CHART_WIDTH}
        margin={MARGIN}
        plotHeight={PLOT_HEIGHT}
        formatTick={compactDecimal}
      />
      {points.map((point, index) => {
        const value = values[index];
        const height = (value / max) * PLOT_HEIGHT;
        const x =
          MARGIN.left + slotWidth * index + slotWidth / 2 - barWidth / 2;
        const y = MARGIN.top + PLOT_HEIGHT - height;
        const formatted =
          metric === 'requests'
            ? formatInteger(value)
            : formatCompactNumber(value);
        return (
          <rect
            key={`${point.label}-${index}`}
            className={`usage-chart-bar usage-chart-bar--${metric}`}
            x={x}
            y={y}
            width={barWidth}
            height={Math.max(height, value > 0 ? 2 : 0)}
            rx={4}
          >
            <title>{`${point.label} · ${metricLabel} ${formatted}`}</title>
          </rect>
        );
      })}
      <HourlyBarAxisLabels points={points} />
    </svg>
  );
}

const latencyPointX = (index: number, count: number): number =>
  count > 1
    ? LATENCY_MARGIN.left +
      (index / (count - 1)) * LATENCY_PLOT_WIDTH
    : LATENCY_MARGIN.left + LATENCY_PLOT_WIDTH / 2;

const HourlyLatencyAxisLabels = ({
  points
}: {
  points: readonly HourlyUsagePoint[];
}) => {
  const stride = Math.max(1, Math.ceil(points.length / 8));
  return (
    <g aria-hidden="true">
      {points.map((point, index) => {
        if (
          points.length > 8 &&
          index !== points.length - 1 &&
          index % stride !== 0
        ) {
          return null;
        }
        return (
          <text
            key={`${point.label}-${index}`}
            className="usage-chart-axis-label"
            x={latencyPointX(index, points.length)}
            y={LATENCY_HEIGHT - 10}
            textAnchor="middle"
          >
            {point.label}
          </text>
        );
      })}
    </g>
  );
};

export function HourlyLatencyChart({
  points
}: {
  points: readonly HourlyUsagePoint[];
}) {
  if (points.length === 0) {
    return null;
  }
  const available = points
    .map((point) => point.avgTtftMs)
    .filter(
      (value): value is number => value !== null && Number.isFinite(value)
    );
  const max = niceMax(Math.max(...available, 0));
  const segments: string[] = [];
  let currentSegment: string[] = [];
  points.forEach((point, index) => {
    if (point.avgTtftMs === null || !Number.isFinite(point.avgTtftMs)) {
      if (currentSegment.length > 0) {
        segments.push(currentSegment.join(' '));
        currentSegment = [];
      }
      return;
    }
    const x = latencyPointX(index, points.length);
    const y =
      LATENCY_MARGIN.top +
      LATENCY_PLOT_HEIGHT -
      (Math.max(0, point.avgTtftMs) / max) * LATENCY_PLOT_HEIGHT;
    currentSegment.push(
      `${currentSegment.length === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`
    );
  });
  if (currentSegment.length > 0) {
    segments.push(currentSegment.join(' '));
  }

  return (
    <svg
      className="usage-chart-svg hourly-latency-chart"
      viewBox={`0 0 ${LATENCY_WIDTH} ${LATENCY_HEIGHT}`}
      role="img"
      aria-label="平均首 Token 延迟折线图"
    >
      <GenericGrid
        max={max}
        width={LATENCY_WIDTH}
        margin={LATENCY_MARGIN}
        plotHeight={LATENCY_PLOT_HEIGHT}
        formatTick={formatLatencyTick}
      />
      {segments.map((path, index) => (
        <path
          key={`${path}-${index}`}
          className="usage-chart-line usage-chart-line--latency"
          d={path}
        />
      ))}
      {points.map((point, index) => {
        if (point.avgTtftMs === null || !Number.isFinite(point.avgTtftMs)) {
          return null;
        }
        const x = latencyPointX(index, points.length);
        const y =
          LATENCY_MARGIN.top +
          LATENCY_PLOT_HEIGHT -
          (Math.max(0, point.avgTtftMs) / max) * LATENCY_PLOT_HEIGHT;
        return (
          <circle
            key={`${point.label}-${index}`}
            className="usage-chart-dot usage-chart-dot--latency"
            cx={x}
            cy={y}
            r={3}
          >
            <title>{`${point.label} · 平均首 Token 延迟 ${formatInteger(point.avgTtftMs)} ms`}</title>
          </circle>
        );
      })}
      <HourlyLatencyAxisLabels points={points} />
    </svg>
  );
}

export function UsageBarChart({
  days,
  metric,
  mode = 'daily7'
}: {
  days: readonly UsageDay[];
  metric: UsageTrendMetric;
  mode?: UsageChartMode;
}) {
  const series =
    mode === 'daily7'
      ? fillTrendDays(days)
      : [...days].sort((left, right) => left.date.localeCompare(right.date));
  if (series.length === 0) {
    return null;
  }
  const values = series.map((day) => metricValue(day, metric));
  const max = niceMax(Math.max(...values, 0));
  const slotWidth = PLOT_WIDTH / series.length;
  const barWidth = Math.min(38, Math.max(6, slotWidth * 0.5));

  return (
    <svg
      className="usage-chart-svg"
      viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
      role="img"
      aria-label={`${METRIC_LABELS[metric]}柱状图`}
    >
      <ChartGrid max={max} metric={metric} />
      {series.map((day, index) => {
        const value = metricValue(day, metric);
        const height = (value / max) * PLOT_HEIGHT;
        const x =
          MARGIN.left + slotWidth * index + slotWidth / 2 - barWidth / 2;
        const y = MARGIN.top + PLOT_HEIGHT - height;
        return (
          <rect
            key={`${day.date}-${index}`}
            className="usage-chart-bar"
            x={x}
            y={y}
            width={barWidth}
            height={Math.max(height, value > 0 ? 2 : 0)}
            rx={5}
          >
            <title>{`${day.date} · ${METRIC_LABELS[metric]} ${formatValue(value, metric)}`}</title>
          </rect>
        );
      })}
      <XAxisLabels days={series} />
    </svg>
  );
}
