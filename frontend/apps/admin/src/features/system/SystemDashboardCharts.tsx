import { Card, Col, Empty, Row, Statistic } from 'antd';
import type { DashboardPanel, DashboardSeries } from '../../api/system';

const COLORS = [
  '#1677ff',
  '#52c41a',
  '#faad14',
  '#ff4d4f',
  '#722ed1',
  '#13c2c2',
  '#eb2f96'
];

function clock(ts: number): string {
  return new Date(ts * 1000).toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
    timeZone: 'Asia/Shanghai'
  });
}

function formatValue(value: number | null | undefined, unit: string): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return '—';
  }
  const abs = Math.abs(value);
  const text =
    abs >= 1000
      ? value.toFixed(0)
      : abs >= 100
        ? value.toFixed(1)
        : abs >= 10
          ? value.toFixed(1)
          : value.toFixed(2);
  return unit ? `${text} ${unit}` : text;
}

function statTone(panel: DashboardPanel): string {
  const value = panel.value;
  if (value === null || value === undefined) {
    return '#8c8c8c';
  }
  if (panel.id === 'heartbeat_age') {
    return value > 30 ? '#ff4d4f' : '#52c41a';
  }
  if (panel.id === 'stream_lag') {
    return value > 500 ? '#ff4d4f' : value > 100 ? '#faad14' : '#52c41a';
  }
  if (panel.id === 'dlq_length') {
    return value > 0 ? '#ff4d4f' : '#52c41a';
  }
  return value > 0 ? '#faad14' : '#52c41a';
}

function Sparkline({ series }: { series: DashboardSeries[] }) {
  const points = series.flatMap((item) => item.points);
  if (points.length === 0) {
    return null;
  }
  const minX = Math.min(...points.map(([x]) => x));
  const maxX = Math.max(...points.map(([x]) => x));
  const maxY = Math.max(1, ...points.map(([, y]) => y));
  const width = 100;
  const height = 28;
  const coords = points
    .map(([x, y]) => {
      const px = maxX === minX ? 0 : ((x - minX) / (maxX - minX)) * width;
      const py = height - (Math.max(0, y) / maxY) * (height - 2) - 1;
      return `${px.toFixed(1)},${py.toFixed(1)}`;
    })
    .join(' ');
  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      width="100%"
      height={28}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <polyline
        fill="none"
        stroke="#52c41a"
        strokeWidth="1.5"
        points={coords}
      />
    </svg>
  );
}

function StatPanel({ panel }: { panel: DashboardPanel }) {
  return (
    <Card size="small" title={panel.title} loading={false}>
      <Statistic
        value={panel.value === null ? '—' : formatValue(panel.value, '')}
        suffix={panel.unit}
        valueStyle={{ color: statTone(panel), fontSize: 30 }}
      />
      <div style={{ height: 28, marginTop: 4 }}>
        <Sparkline series={panel.series} />
      </div>
    </Card>
  );
}

function TimeSeriesChart({ panel }: { panel: DashboardPanel }) {
  const allPoints = panel.series.flatMap((item) => item.points);
  if (allPoints.length === 0) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="暂无监控数据"
        style={{ margin: '24px 0' }}
      />
    );
  }
  const width = 640;
  const height = 220;
  const left = 48;
  const right = 16;
  const top = 12;
  const bottom = 28;
  const plotW = width - left - right;
  const plotH = height - top - bottom;
  const minX = Math.min(...allPoints.map(([x]) => x));
  const maxX = Math.max(...allPoints.map(([x]) => x));
  const rawMaxY = Math.max(1, ...allPoints.map(([, y]) => y));
  const maxY = rawMaxY <= 1 ? 1 : Math.ceil(rawMaxY * 1.15);
  const xFor = (x: number) =>
    left + (maxX === minX ? 0 : ((x - minX) / (maxX - minX)) * plotW);
  const yFor = (y: number) =>
    top + plotH - (Math.max(0, y) / maxY) * plotH;
  const yTicks = [0, 0.25, 0.5, 0.75, 1];
  const xTicks = [0, 0.25, 0.5, 0.75, 1];

  return (
    <div>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        width="100%"
        height={220}
        role="img"
        aria-label={`${panel.title}折线图`}
      >
        {yTicks.map((ratio) => {
          const y = top + plotH - ratio * plotH;
          return (
            <g key={`y-${ratio}`}>
              <line
                x1={left}
                x2={width - right}
                y1={y}
                y2={y}
                stroke="currentColor"
                strokeOpacity={0.12}
              />
              <text
                x={left - 6}
                y={y + 4}
                textAnchor="end"
                fontSize={11}
                fill="currentColor"
                fillOpacity={0.55}
              >
                {formatValue(maxY * ratio, '').replace(/\.00$/, '')}
              </text>
            </g>
          );
        })}
        {xTicks.map((ratio) => {
          const x = left + ratio * plotW;
          const ts = minX + ratio * (maxX - minX);
          return (
            <g key={`x-${ratio}`}>
              <line
                x1={x}
                x2={x}
                y1={top}
                y2={top + plotH}
                stroke="currentColor"
                strokeOpacity={0.06}
              />
              <text
                x={x}
                y={height - 8}
                textAnchor="middle"
                fontSize={11}
                fill="currentColor"
                fillOpacity={0.55}
              >
                {clock(ts)}
              </text>
            </g>
          );
        })}
        {panel.series.map((series, index) => {
          const color = COLORS[index % COLORS.length];
          const coords = series.points
            .map(([x, y]) => `${xFor(x).toFixed(1)},${yFor(y).toFixed(1)}`)
            .join(' ');
          return (
            <polyline
              key={`${series.label}-${index}`}
              fill="none"
              stroke={color}
              strokeWidth={1.8}
              points={coords}
            />
          );
        })}
      </svg>
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          gap: '6px 16px',
          fontSize: 12,
          color: 'rgba(0,0,0,0.65)'
        }}
      >
        {panel.series.map((series, index) => {
          const last = series.points[series.points.length - 1]?.[1];
          return (
            <span
              key={`${series.label}-legend-${index}`}
              style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}
            >
              <span
                style={{
                  width: 14,
                  height: 3,
                  background: COLORS[index % COLORS.length],
                  display: 'inline-block'
                }}
              />
              {series.label}
              {last !== undefined ? `：${formatValue(last, panel.unit)}` : ''}
            </span>
          );
        })}
      </div>
    </div>
  );
}

export function SystemDashboardCharts({
  stats,
  charts,
  loading
}: {
  stats: DashboardPanel[];
  charts: DashboardPanel[];
  loading: boolean;
}) {
  return (
    <>
      <Row gutter={[16, 16]}>
        {stats.map((panel) => (
          <Col key={panel.id} xs={24} sm={12} xl={6}>
            <StatPanel panel={panel} />
          </Col>
        ))}
        {stats.length === 0 && loading
          ? Array.from({ length: 4 }).map((_, index) => (
              <Col key={`stat-loading-${index}`} xs={24} sm={12} xl={6}>
                <Card size="small" loading />
              </Col>
            ))
          : null}
      </Row>
      <Row gutter={[16, 16]} style={{ marginTop: 16 }}>
        {charts.map((panel) => (
          <Col key={panel.id} xs={24} xl={12}>
            <Card size="small" title={panel.title} loading={loading}>
              <TimeSeriesChart panel={panel} />
            </Card>
          </Col>
        ))}
        {charts.length === 0 && loading
          ? Array.from({ length: 6 }).map((_, index) => (
              <Col key={`chart-loading-${index}`} xs={24} xl={12}>
                <Card size="small" loading />
              </Col>
            ))
          : null}
      </Row>
    </>
  );
}
