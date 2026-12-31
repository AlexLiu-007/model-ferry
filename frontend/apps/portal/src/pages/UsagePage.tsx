import { ReloadOutlined } from '@ant-design/icons';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Button,
  Card,
  Col,
  Row,
  Segmented,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatMoney } from '@model-ferry/shared-utils';
import { listKeys } from '../api/keys';
import {
  getUsageOverview,
  getUsageReport,
  type UsageReportItem
} from '../api/usage';
import { describeApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';
import {
  formatCompactNumber,
  formatInteger,
  formatSuccessRate,
  reportRowKey,
  shanghaiRecentRange,
  shanghaiTodayRange,
  totalCacheTokens
} from './usage/format';
import { KeyLabel } from './usage/KeyLabel';
import { OnboardingCard } from './usage/OnboardingCard';
import {
  aggregateMonthlyDays,
  buildTodayHourlyPoints,
  HourlyBarChart,
  HourlyLatencyChart,
  UsageBarChart,
  UsageLineChart,
  type UsageChartMode
} from './usage/UsageCharts';

type DashboardPeriod = 'today' | 'week' | 'month' | 'halfyear' | 'year';

const PERIOD_OPTIONS: Array<{ label: string; value: DashboardPeriod }> = [
  { label: '今日', value: 'today' },
  { label: '近一周', value: 'week' },
  { label: '近一个月', value: 'month' },
  { label: '近半年', value: 'halfyear' },
  { label: '近一年', value: 'year' }
];

const PERIOD_LABELS: Record<DashboardPeriod, string> = {
  today: '今日',
  week: '近一周',
  month: '近一个月',
  halfyear: '近半年',
  year: '近一年'
};

function DashboardStatCard({
  label,
  value,
  meta,
  title
}: {
  label: string;
  value: string;
  meta: string;
  title?: string;
}) {
  return (
    <div className="dashboard-stat-card" title={title}>
      <span className="dashboard-stat-card__label">{label}</span>
      <strong className="dashboard-stat-card__value">{value}</strong>
      <span className="dashboard-stat-card__meta">{meta}</span>
    </div>
  );
}

export function UsagePage() {
  const { user } = useAuth();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [period, setPeriod] = useState<DashboardPeriod>('today');
  const [consumptionMetric, setConsumptionMetric] = useState<
    'tokens' | 'cost_micro'
  >('tokens');

  const now = new Date();
  const today = shanghaiTodayRange(now);
  let selectedRange = today;
  if (period === 'week') {
    selectedRange = shanghaiRecentRange(7, now);
  } else if (period === 'month') {
    selectedRange = shanghaiRecentRange(30, now);
  } else if (period === 'halfyear') {
    selectedRange = shanghaiRecentRange(183, now);
  } else if (period === 'year') {
    selectedRange = shanghaiRecentRange(365, now);
  }

  const overviewQuery = useQuery({
    queryKey: ['usage-overview', period, selectedRange.from, selectedRange.to],
    queryFn: () =>
      getUsageOverview({ from: selectedRange.from, to: selectedRange.to })
  });
  const topModelsQuery = useQuery({
    queryKey: [
      'usage-report',
      'dashboard-model',
      period,
      selectedRange.from,
      selectedRange.to
    ],
    queryFn: () =>
      getUsageReport({
        page: 1,
        pageSize: 5,
        groupBy: 'model',
        from: selectedRange.from,
        to: selectedRange.to
      })
  });
  const topKeysQuery = useQuery({
    queryKey: [
      'usage-report',
      'dashboard-key',
      period,
      selectedRange.from,
      selectedRange.to
    ],
    queryFn: () =>
      getUsageReport({
        page: 1,
        pageSize: 5,
        groupBy: 'key',
        from: selectedRange.from,
        to: selectedRange.to
      })
  });

  const overview = overviewQuery.data;
  const hasOverview = overviewQuery.isSuccess && overview !== undefined;
  const statsLoading = overviewQuery.isLoading;
  const statsPlaceholder = statsLoading ? '加载中…' : '加载失败';
  const requests = overview?.requests ?? 0;
  const successCount = overview?.success_count ?? 0;
  const errorCount = overview?.error_count ?? 0;
  const canceledCount = overview?.canceled_count ?? 0;
  const promptTokens = overview?.prompt_tokens ?? 0;
  const completionTokens = overview?.completion_tokens ?? 0;
  const totalTokens = overview?.total_tokens ?? 0;
  const cachedTokens = overview?.cached_input_tokens ?? 0;
  const cacheWriteTokens = overview?.cache_write_tokens ?? 0;
  const hasUsage = hasOverview && requests > 0;
  const cacheHitRate =
    hasUsage && overview?.cache_hit_rate != null
      ? overview.cache_hit_rate * 100
      : null;

  const onboardingEligible =
    period === 'today' &&
    hasOverview &&
    requests === 0 &&
    user !== null &&
    user !== undefined;
  const onboardingKeysQuery = useQuery({
    queryKey: ['usage-onboarding-keys', user?.tenant_id, user?.id],
    queryFn: () => listKeys({ page: 1, page_size: 1 }),
    enabled: onboardingEligible
  });
  const showOnboarding =
    onboardingEligible &&
    onboardingKeysQuery.isSuccess &&
    onboardingKeysQuery.data.total === 0;

  const periodLabel = PERIOD_LABELS[period];
  const elapsedMinutes = Math.max(
    1,
    (now.getTime() - new Date(selectedRange.from).getTime()) / 60_000
  );

  const rawChartDays = overview?.days ?? [];
  const chartDays =
    period === 'halfyear' || period === 'year'
      ? aggregateMonthlyDays(rawChartDays)
      : rawChartDays;
  const chartMode: UsageChartMode = period === 'week' ? 'daily7' : 'direct';
  const chartRangeLabel =
    period === 'halfyear' || period === 'year'
      ? `${periodLabel}（按月）`
      : periodLabel;
  const chartLoading = overviewQuery.isLoading;
  const chartEmptyText = (emptyText: string): string =>
    overviewQuery.isError
      ? '加载失败，请稍后重试'
      : chartLoading
        ? '加载中...'
        : emptyText;
  const hourlyData =
    hasOverview && period === 'today' && Array.isArray(overview?.hours)
      ? overview.hours
      : null;
  const hourlyLayout =
    period === 'today' &&
    (overview === undefined || Array.isArray(overview?.hours));
  const hourlyPoints = hourlyData
    ? buildTodayHourlyPoints(
        hourlyData,
        selectedRange.dayjsEnd.format('YYYY-MM-DD'),
        now
      )
    : [];

  const statCards = [
    {
      label: '请求数',
      value: hasOverview ? formatInteger(requests) : '—',
      meta: hasOverview
        ? `成功 ${formatInteger(successCount)} · 失败 ${formatInteger(errorCount)} · 成功率 ${formatSuccessRate(overview?.success_rate ?? 0)}${canceledCount > 0 ? ` · 取消 ${formatInteger(canceledCount)}` : ''}`
        : statsPlaceholder
    },
    {
      label: '平均 RPM',
      value: hasOverview
        ? formatCompactNumber(requests / elapsedMinutes)
        : '—',
      meta: hasOverview
        ? `${periodLabel}平均每分钟请求数`
        : statsPlaceholder
    },
    {
      label: 'Tokens',
      value: hasOverview ? formatInteger(totalTokens) : '—',
      meta: hasOverview
        ? `输入 ${formatInteger(promptTokens)} · 输出 ${formatInteger(completionTokens)}`
        : statsPlaceholder
    },
    {
      label: '平均 TPM',
      value: hasOverview
        ? formatCompactNumber(totalTokens / elapsedMinutes)
        : '—',
      meta: hasOverview
        ? `${periodLabel}平均每分钟 Token 数`
        : statsPlaceholder
    },
    {
      label: '缓存命中率',
      value:
        hasOverview && cacheHitRate !== null
          ? `${cacheHitRate.toFixed(2)}%`
          : '—',
      meta: hasOverview
        ? `缓存命中 ${formatInteger(cachedTokens)} · 写入 ${formatInteger(cacheWriteTokens)}`
        : statsPlaceholder,
      title: hasOverview
        ? `缓存总量 ${formatInteger(totalCacheTokens(overview ?? {}))} · 缓存命中 ${formatInteger(cachedTokens)} · 缓存写入 ${formatInteger(cacheWriteTokens)}`
        : undefined
    },
    {
      label: '实际费用',
      value: hasOverview
        ? formatMoney(overview?.cost_micro ?? 0, 'CNY')
        : '—',
      meta: hasOverview
        ? hasUsage
          ? `${periodLabel}实际结算金额`
          : '当前周期暂无调用'
        : statsPlaceholder
    },
    {
      label: '平均首包',
      value: hasOverview
        ? `${formatInteger(overview?.avg_ttft_ms ?? 0)} ms`
        : '—',
      meta: hasOverview
        ? `平均耗时 ${formatInteger(overview?.avg_duration_ms ?? 0)} ms`
        : statsPlaceholder
    }
  ];

  const topModelColumns: TableProps<UsageReportItem>['columns'] = [
    {
      title: '模型',
      key: 'model',
      ellipsis: true,
      render: (_, record) => record.model || '—'
    },
    {
      title: '请求数',
      dataIndex: 'requests',
      key: 'requests',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '输入 Tokens',
      dataIndex: 'prompt_tokens',
      key: 'prompt_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '输出 Tokens',
      dataIndex: 'completion_tokens',
      key: 'completion_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '总 Tokens',
      dataIndex: 'total_tokens',
      key: 'total_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '消费金额（元）',
      dataIndex: 'cost_micro',
      key: 'cost_micro',
      align: 'right',
      render: (value: number) => formatMoney(value, 'CNY')
    }
  ];

  const topKeyColumns: TableProps<UsageReportItem>['columns'] = [
    {
      title: 'API Key',
      key: 'key',
      ellipsis: true,
      render: (_, record) => <KeyLabel item={record} />
    },
    ...topModelColumns.slice(1)
  ];

  const refreshData = () => {
    for (const queryKey of [
      ['usage-overview'],
      ['usage-report'],
      ['usage-requests']
    ]) {
      void queryClient.invalidateQueries({ queryKey });
    }
  };

  const overviewError = overviewQuery.isError
    ? describeApiError(overviewQuery.error, '加载仪表盘总览失败')
    : null;
  const topModelsError = topModelsQuery.isError
    ? describeApiError(topModelsQuery.error, '加载模型用量排行失败')
    : null;
  const topKeysError = topKeysQuery.isError
    ? describeApiError(topKeysQuery.error, '加载 Key 用量排行失败')
    : null;

  return (
    <PageContainer
      title="仪表盘"
      subtitle="掌握周期消费、Token 用量、缓存效率与调用健康度"
      extra={
        <div className="dashboard-actions">
          <Segmented
            value={period}
            options={PERIOD_OPTIONS}
            onChange={(value) => setPeriod(value as DashboardPeriod)}
          />
          <Button
            icon={<ReloadOutlined aria-hidden="true" />}
            loading={
              overviewQuery.isFetching ||
              topModelsQuery.isFetching ||
              topKeysQuery.isFetching
            }
            onClick={refreshData}
          >
            刷新
          </Button>
        </div>
      }
    >
      {overviewError && (
        <Alert
          className="portal-error"
          type="error"
          showIcon
          message={overviewError.message}
          description={overviewError.description}
          action={
            <Button size="small" onClick={() => void overviewQuery.refetch()}>
              重试
            </Button>
          }
        />
      )}
      <div className="dashboard-stat-board">
        <Row gutter={[12, 12]}>
          {statCards.slice(0, 4).map((card) => (
            <Col xs={12} xl={6} key={card.label}>
              <DashboardStatCard {...card} />
            </Col>
          ))}
        </Row>
        <Row gutter={[12, 12]} className="dashboard-stat-board__second-row">
          {statCards.slice(4).map((card) => (
            <Col xs={24} md={8} key={card.label}>
              <DashboardStatCard {...card} />
            </Col>
          ))}
        </Row>
      </div>
      {showOnboarding && user && (
        <OnboardingCard
          isOwner={user.role === 'owner'}
          tenantId={user.tenant_id}
          userId={user.id}
        />
      )}
      {hourlyLayout ? (
        <>
          <Row className="dashboard-chart-row" gutter={[16, 16]}>
            <Col xs={24} xl={12}>
              <Card
                className="portal-card dashboard-chart-card"
                title="每小时请求数"
              >
                {hasOverview && hourlyPoints.length > 0 ? (
                  <HourlyBarChart
                    points={hourlyPoints}
                    metric="requests"
                    ariaLabel="每小时请求数柱状图"
                  />
                ) : (
                  <div className="usage-chart-empty">
                    {chartEmptyText('暂无可展示的每小时调用')}
                  </div>
                )}
                <p className="dashboard-chart-caption">
                  按整点分段，只统计所选时段。
                </p>
              </Card>
            </Col>
            <Col xs={24} xl={12}>
              <Card
                className="portal-card dashboard-chart-card"
                title="每小时 TPM"
              >
                {hasOverview && hourlyPoints.length > 0 ? (
                  <HourlyBarChart
                    points={hourlyPoints}
                    metric="tpm"
                    ariaLabel="每小时 TPM 柱状图"
                  />
                ) : (
                  <div className="usage-chart-empty">
                    {chartEmptyText('暂无可展示的每小时 Token 速度')}
                  </div>
                )}
                <p className="dashboard-chart-caption">
                  每小时平均每分钟的 Token 数。
                </p>
              </Card>
            </Col>
          </Row>
          <Row className="dashboard-chart-row">
            <Col span={24}>
              <Card
                className="portal-card dashboard-chart-card dashboard-latency-card"
                title="平均首 Token 延迟"
              >
                {hasOverview && hourlyPoints.length > 0 ? (
                  <HourlyLatencyChart points={hourlyPoints} />
                ) : (
                  <div className="usage-chart-empty">
                    {chartEmptyText('暂无可展示的首 Token 延迟样本')}
                  </div>
                )}
                <p className="dashboard-chart-caption">
                  含上游等待，断线表示没有样本。
                </p>
              </Card>
            </Col>
          </Row>
        </>
      ) : (
        <Row className="dashboard-chart-row" gutter={[16, 16]}>
          <Col xs={24} xl={14}>
            <Card
              className="portal-card dashboard-chart-card"
              title={`${chartRangeLabel}调用趋势`}
              extra={
                <Tag color="blue" bordered={false}>
                  请求数
                </Tag>
              }
            >
              {hasOverview && chartDays.length > 0 ? (
                <UsageLineChart
                  days={chartDays}
                  metric="requests"
                  mode={chartMode}
                />
              ) : (
                <div className="usage-chart-empty">
                  {chartEmptyText('暂无可展示的调用趋势')}
                </div>
              )}
            </Card>
          </Col>
          <Col xs={24} xl={10}>
            <Card
              className="portal-card dashboard-chart-card"
              title={`${chartRangeLabel}资源消耗`}
              extra={
                <Segmented
                  size="small"
                  value={consumptionMetric}
                  options={[
                    { label: 'Token', value: 'tokens' },
                    { label: '消费', value: 'cost_micro' }
                  ]}
                  onChange={(value) =>
                    setConsumptionMetric(value as 'tokens' | 'cost_micro')
                  }
                />
              }
            >
              {hasOverview && chartDays.length > 0 ? (
                <UsageBarChart
                  days={chartDays}
                  metric={consumptionMetric}
                  mode={chartMode}
                />
              ) : (
                <div className="usage-chart-empty">
                  {chartEmptyText('暂无可展示的资源消耗')}
                </div>
              )}
            </Card>
          </Col>
        </Row>
      )}
      <Card
        className="portal-card dashboard-table-card"
        title={`模型 Top 5 · ${periodLabel}`}
        extra={
          <Button type="link" size="small" onClick={() => navigate('/bills')}>
            查看用量账单
          </Button>
        }
      >
        {topModelsError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={topModelsError.message}
            description={topModelsError.description}
            action={
              <Button
                size="small"
                onClick={() => void topModelsQuery.refetch()}
              >
                重试
              </Button>
            }
          />
        )}
        <Table<UsageReportItem>
          rowKey={(record) => reportRowKey(record, 'model')}
          size="small"
          columns={topModelColumns}
          dataSource={topModelsQuery.isError ? [] : (topModelsQuery.data?.items ?? [])}
          loading={topModelsQuery.isFetching}
          pagination={false}
          scroll={{ x: 760 }}
          locale={{
            emptyText: topModelsQuery.isError
              ? '加载失败，请重试'
              : topModelsQuery.isLoading
                ? '加载中…'
                : '当前周期暂无模型用量'
          }}
        />
      </Card>
      <Card
        className="portal-card dashboard-table-card"
        title={`API Key Top 5 · ${periodLabel}`}
        extra={
          <Button type="link" size="small" onClick={() => navigate('/bills')}>
            查看用量账单
          </Button>
        }
      >
        {topKeysError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={topKeysError.message}
            description={topKeysError.description}
            action={
              <Button size="small" onClick={() => void topKeysQuery.refetch()}>
                重试
              </Button>
            }
          />
        )}
        <Table<UsageReportItem>
          rowKey={(record) => reportRowKey(record, 'key')}
          size="small"
          columns={topKeyColumns}
          dataSource={topKeysQuery.isError ? [] : (topKeysQuery.data?.items ?? [])}
          loading={topKeysQuery.isFetching}
          pagination={false}
          scroll={{ x: 760 }}
          locale={{
            emptyText: topKeysQuery.isError
              ? '加载失败，请重试'
              : topKeysQuery.isLoading
                ? '加载中…'
                : '当前周期暂无 Key 用量'
          }}
        />
      </Card>
    </PageContainer>
  );
}
