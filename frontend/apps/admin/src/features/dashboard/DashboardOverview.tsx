import {
  CheckCircleFilled,
  ClusterOutlined,
  FileSearchOutlined,
  KeyOutlined,
  SafetyCertificateOutlined,
  SettingOutlined,
  TagsOutlined,
  TeamOutlined,
  WalletOutlined
} from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  Card,
  Col,
  Row,
  Segmented,
  Skeleton,
  Space
} from 'antd';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  formatMoney,
  shanghaiRecentRange,
  shanghaiTodayRange
} from '@model-ferry/shared-utils';
import { getUsageOverview } from '../../api/usage';
import { useAuth } from '../../auth/useAuth';
import { usePermissions } from '../../auth/usePermissions';
import { describeApiError } from '../../app/feedback';
import { useChangePassword } from '../auth/ChangePasswordProvider';
import {
  formatInteger,
  formatSuccessRate
} from '../usage/format';
import {
  buildDashboardDays,
  ChannelProfitChart,
  ChannelTtftChart,
  ProfitTrendChart,
  RequestTrendChart,
  type DashboardPeriod
} from './DashboardCharts';
import { RecentActivityCard } from './RecentActivityCard';

const PERIOD_OPTIONS: Array<{ label: string; value: DashboardPeriod }> = [
  { label: '今日', value: 'today' },
  { label: '近 7 天', value: '7d' },
  { label: '近 30 天', value: '30d' }
];

const periodLabel = (period: DashboardPeriod): string =>
  PERIOD_OPTIONS.find((item) => item.value === period)?.label ?? '近 7 天';

const periodDayCount = (period: DashboardPeriod): number => {
  if (period === 'today') {
    return 1;
  }
  return period === '7d' ? 7 : 30;
};

export function DashboardOverview() {
  const { user } = useAuth();
  const { openChangePassword } = useChangePassword();
  const navigate = useNavigate();
  const [period, setPeriod] = useState<DashboardPeriod>('7d');
  const { can, roleLabel } = usePermissions();
  const canFinancial = can('usage:financial');
  const accountStatus = user?.status === 'disabled' ? '已停用' : '正常';

  const overviewRange =
    period === 'today'
      ? shanghaiTodayRange()
      : shanghaiRecentRange(periodDayCount(period));
  const overviewFrom = overviewRange.from;
  const overviewTo = overviewRange.to;
  const usageQuery = useQuery({
    queryKey: ['usage-overview', overviewFrom, overviewTo],
    queryFn: () => getUsageOverview({ from: overviewFrom, to: overviewTo })
  });
  const overview = usageQuery.isSuccess ? usageQuery.data : undefined;
  const hasUsage = (overview?.requests ?? 0) > 0;
  const costMicro = overview?.cost_micro ?? 0;
  const upstreamCostMicro = overview?.upstream_cost_micro ?? 0;
  const profitMicro = overview?.profit_micro ?? 0;
  const profitRate = costMicro > 0 ? profitMicro / costMicro : null;
  const overviewError = usageQuery.isError
    ? describeApiError(usageQuery.error, '加载用量概览失败')
    : null;
  const usageItems = [
    {
      label: '请求数',
      value: overview ? formatInteger(overview.requests) : '—'
    },
    {
      label: '总 Token',
      value: overview ? formatInteger(overview.total_tokens) : '—'
    },
    ...(canFinancial
      ? [
          {
            label: '成本',
            value: overview ? formatMoney(costMicro, 'CNY') : '—'
          },
          {
            label: '上游成本',
            value: overview ? formatMoney(upstreamCostMicro, 'CNY') : '—'
          },
          {
            label: '毛利',
            value: overview ? formatMoney(profitMicro, 'CNY') : '—'
          },
          {
            label: '毛利率',
            value: !overview
              ? '—'
              : profitRate === null
                ? '—'
                : `${(profitRate * 100).toFixed(1)}%`
          }
        ]
      : []),
    {
      label: '成功率',
      value: overview ? formatSuccessRate(overview.success_rate) : '—'
    },
    {
      label: '平均首包',
      value: overview ? `${overview.avg_ttft_ms} ms` : '—'
    }
  ];
  const periodDays = buildDashboardDays(period, overview?.days ?? []);
  const channels = overview?.channels ?? [];

  return (
    <section className="mf-page dashboard-page" aria-label="仪表盘">
      <Card
        className="dashboard-card dashboard-usage"
        title={`用量概览（${periodLabel(period)}）`}
        extra={
          <Space size={10} wrap>
            <span className="dashboard-usage__range">
              按北京时间（UTC+8）统计
            </span>
            <Segmented
              size="small"
              value={period}
              options={PERIOD_OPTIONS}
              aria-label="统计周期"
              onChange={(value) => setPeriod(value as DashboardPeriod)}
            />
          </Space>
        }
      >
        {overviewError && (
          <Alert
            className="dashboard-usage__error"
            type="error"
            showIcon
            message={overviewError.message}
            description={overviewError.description}
            action={
              <Button
                size="small"
                loading={usageQuery.isFetching}
                onClick={() => void usageQuery.refetch()}
              >
                重试
              </Button>
            }
            style={{ marginBottom: 12 }}
          />
        )}
        {usageQuery.isLoading ? (
          <Skeleton active paragraph={{ rows: 2 }} />
        ) : (
          <>
            <Row gutter={[16, 16]} className="usage-kpi-grid">
              {usageItems.map((item) => (
                <Col xs={12} sm={8} xl={6} key={item.label}>
                  <div className="usage-kpi-item">
                    <span className="usage-kpi-label">{item.label}</span>
                    <strong className="usage-kpi-value">{item.value}</strong>
                  </div>
                </Col>
              ))}
            </Row>
            {usageQuery.isSuccess && !hasUsage && (
              <p className="dashboard-card__hint usage-kpi-hint">
                暂无用量数据
              </p>
            )}
          </>
        )}
      </Card>
      {overview && (
        <>
          <Row gutter={[20, 20]} className="dashboard-charts-row">
            {canFinancial && (
              <Col xs={24} xl={15}>
                <Card
                  className="dashboard-card dashboard-chart-card"
                  title="利润分析"
                  extra={
                    <span className="dashboard-chart-card__hint">
                      成本 · 上游成本 · 毛利
                    </span>
                  }
                >
                  <ProfitTrendChart points={periodDays} />
                </Card>
              </Col>
            )}
            <Col xs={24} xl={canFinancial ? 9 : 24}>
              <Card
                className="dashboard-card dashboard-chart-card"
                title="每日请求数"
                  extra={
                    <span className="dashboard-chart-card__hint">
                      按北京时间（UTC+8）统计
                    </span>
                  }
              >
                <RequestTrendChart points={periodDays} />
              </Card>
            </Col>
          </Row>
          <Row gutter={[20, 20]} className="dashboard-charts-row">
            <Col xs={24} xl={canFinancial ? 12 : 24}>
              <Card
                className="dashboard-card dashboard-chart-card"
                title="渠道 TTFT 延迟"
                extra={
                  <span className="dashboard-chart-card__hint">
                    成功请求均值 · ms
                  </span>
                }
              >
                <ChannelTtftChart channels={channels} />
              </Card>
            </Col>
            {canFinancial && (
              <Col xs={24} xl={12}>
                <Card
                  className="dashboard-card dashboard-chart-card"
                  title="渠道利润贡献"
                  extra={
                    <span className="dashboard-chart-card__hint">
                      按渠道毛利排序
                    </span>
                  }
                >
                  <ChannelProfitChart channels={channels} />
                </Card>
              </Col>
            )}
          </Row>
        </>
      )}
      <Row gutter={[20, 20]} className="dashboard-row">
        <Col xs={24} lg={12}>
          <Card className="dashboard-card" title="快捷入口">
            <Space wrap size={12}>
              {can('tenant:read') && (
                <Button
                  icon={<TeamOutlined aria-hidden="true" />}
                  onClick={() => navigate('/tenants')}
                >
                  租户管理
                </Button>
              )}
              {can('channel:read') && (
                <Button
                  icon={<ClusterOutlined aria-hidden="true" />}
                  onClick={() => navigate('/channels')}
                >
                  渠道管理
                </Button>
              )}
              {can('model:read') && (
                <Button
                  icon={<TagsOutlined aria-hidden="true" />}
                  onClick={() => navigate('/models')}
                >
                  模型管理
                </Button>
              )}
              {can('usage:read') && (
                <Button
                  icon={<FileSearchOutlined aria-hidden="true" />}
                  onClick={() => navigate('/usage-logs')}
                >
                  用量日志
                </Button>
              )}
              {can('recharge:read') && (
                <Button
                  icon={<WalletOutlined aria-hidden="true" />}
                  onClick={() => navigate('/recharges')}
                >
                  充值审核
                </Button>
              )}
              {can('config:read') && (
                <Button
                  icon={<SettingOutlined aria-hidden="true" />}
                  onClick={() => navigate('/settings')}
                >
                  系统设置
                </Button>
              )}
              {can('admin_user:manage') && (
                <Button
                  icon={<SafetyCertificateOutlined aria-hidden="true" />}
                  onClick={() => navigate('/admin-users')}
                >
                  管理员账号管理
                </Button>
              )}
              <Button
                type="primary"
                icon={<KeyOutlined aria-hidden="true" />}
                onClick={openChangePassword}
              >
                修改密码
              </Button>
            </Space>
            <p className="dashboard-card__hint">
              常用运营入口；修改密码后保持当前登录会话。
            </p>
          </Card>
        </Col>
        <Col xs={24} lg={12}>
          <Card className="dashboard-card" title="会话与账号">
            <ul className="status-list">
              <li>
                <span className="status-label">会话状态</span>
                <span className="status-value status-value--ok">
                  <CheckCircleFilled aria-hidden="true" />
                  会话正常
                </span>
              </li>
              <li>
                <span className="status-label">当前角色</span>
                <span className="status-value">{roleLabel}</span>
              </li>
              <li>
                <span className="status-label">登录账号</span>
                <span className="status-value">{user?.username ?? '--'}</span>
              </li>
              <li>
                <span className="status-label">账号状态</span>
                <span className="status-value">{accountStatus}</span>
              </li>
            </ul>
          </Card>
        </Col>
      </Row>
      {can('audit:read') && <RecentActivityCard />}
    </section>
  );
}
