import { ExclamationCircleOutlined } from '@ant-design/icons';
import { Card, Col, Empty, Row, Statistic, Tooltip } from 'antd';
import type { DashboardPanel, DashboardSeries } from '../../api/system';

const PANEL_HELP: Record<string, string> = {
  heartbeat_age:
    'Worker 消费循环最近一次心跳距今的秒数；数值持续增大说明消费循环可能卡住或 Redis 连接异常。',
  stream_lag:
    'Redis 用量事件流中尚未被 Worker 读取的消息数量；按最近一次指标采集值显示。',
  stream_pending:
    '已投递给 Worker 但尚未确认（ACK）的事件数量；持续升高通常表示处理失败或落库变慢。',
  dlq_length:
    'mf-usage:dlq 死信队列中的事件数量；失败事件进入死信后需要排查并重放。',
  events_by_outcome:
    '按结果统计 Worker 处理事件的速率（5 分钟平均），包含已写入、已确认、重复、失败、进入死信等结果。',
  stream_trend:
    '最近 6 小时消费组积压、待确认条目和死信队列长度的变化趋势。',
  batch_p95:
    'Worker 每批事件处理耗时的 P95（5 分钟窗口），用于观察批量落库延迟。',
  redis_reconnects:
    '最近 5 分钟内 Worker Redis 重连次数和读取超时次数，突增说明 Redis 或网络不稳定。',
  dependencies:
    'Worker / API 对 Redis、数据库的可用状态（1 为正常、0 为异常）以及 PostgreSQL 当前连接数和最大连接数。',
  periodic_tasks:
    '距离 FX 汇率任务和账本对账任务最近一次成功的时间（秒）；持续增大说明周期任务停滞。'
};

function PanelTitle({ panel }: { panel: DashboardPanel }) {
  const help = PANEL_HELP[panel.id];
  return (
    <span>
      {panel.title}
      {help ? (
        <Tooltip title={help} placement="top" overlayStyle={{ maxWidth: 420 }}>
          <ExclamationCircleOutlined
            aria-label={`${panel.title}说明`}
            style={{
              marginLeft: 6,
              color: 'rgba(0, 0, 0, 0.45)',
              cursor: 'help',
              fontSize: 14
            }}
          />
        </Tooltip>
      ) : null}
    </span>
  );
}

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
    <Card size="small" title={<PanelTitle panel={panel} />} loading={false}>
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
            <Card size="small" title={<PanelTitle panel={panel} />} loading={loading}>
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
