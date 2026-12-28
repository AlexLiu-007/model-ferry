import {
  ArrowRightOutlined,
  CheckCircleFilled,
  KeyOutlined,
  SafetyCertificateOutlined
} from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import { Alert, Button, Card, Col, Empty, Row, Segmented, Space, Tag } from 'antd';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDisplayName } from '@model-ferry/shared-utils';
import { getUsageOverview } from '../../api/usage';
import { useAuth } from '../../auth/useAuth';
import { useChangePassword } from '../auth/ChangePasswordProvider';
import {
  formatInteger,
  formatMicroAmount,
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

dayjs.extend(utc);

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
  const displayName = user
    ? formatDisplayName(user.display_name, user.username)
    : '';
  const today = dayjs().format('YYYY年M月D日 dddd');
  const isSuperAdmin = user?.role === 'super_admin';
  const roleLabel = isSuperAdmin ? '超级管理员' : '管理员';
  const accountStatus = user?.status === 'disabled' ? '已停用' : '正常';

  const overviewEnd = dayjs.utc().endOf('day');
  const overviewFrom = overviewEnd
    .subtract(periodDayCount(period) - 1, 'day')
    .startOf('day')
    .toISOString();
  const overviewTo = `${overviewEnd.toISOString().slice(0, -1)}999Z`;
  const usageQuery = useQuery({
    queryKey: ['usage-overview', overviewFrom, overviewTo],
    queryFn: () => getUsageOverview({ from: overviewFrom, to: overviewTo })
  });
  const overview = usageQuery.data;
  const hasUsage = (overview?.requests ?? 0) > 0;
  const costMicro = overview?.cost_micro ?? 0;
  const upstreamCostMicro = overview?.upstream_cost_micro ?? 0;
  const profitMicro = overview?.profit_micro ?? 0;
  const profitRate = costMicro > 0 ? profitMicro / costMicro : null;
  const usageItems = [
    { label: '请求数', value: formatInteger(overview?.requests ?? 0) },
    { label: '总 Token', value: formatInteger(overview?.total_tokens ?? 0) },
    { label: '成本', value: formatMicroAmount(costMicro) },
    { label: '上游成本', value: formatMicroAmount(upstreamCostMicro) },
    { label: '毛利', value: formatMicroAmount(profitMicro) },
    {
      label: '毛利率',
      value: profitRate === null ? '—' : `${(profitRate * 100).toFixed(1)}%`
    },
    {
      label: '成功率',
      value: formatSuccessRate(overview?.success_rate ?? 0)
    },
    { label: '平均首包', value: `${overview?.avg_ttft_ms ?? 0} ms` }
  ];
  const periodDays = buildDashboardDays(period, overview?.days ?? []);
  const channels = overview?.channels ?? [];

  return (
    <PageContainer
      title={`欢迎回来，${displayName}`}
      subtitle={`${today} · ${roleLabel}`}
    >
      <Card className="dashboard-hero">
        <span className="eyebrow">运营工作台</span>
        <h2 className="dashboard-hero__title">
          Model Ferry 模渡 · 统一运营管理端
        </h2>
        <p className="dashboard-hero__desc">
          管理租户、渠道、模型路由与计费审核。下方会话信息来自当前登录账号数据。
        </p>
        <div className="dashboard-meta">
          <Tag color="blue">{roleLabel}</Tag>
          <span>{today}</span>
        </div>
      </Card>
      <Card
        className="dashboard-card dashboard-usage"
        title={`用量概览（${periodLabel(period)}）`}
        extra={
          <Space size={10} wrap>
            <span className="dashboard-usage__range">UTC 日界</span>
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
        {!hasUsage && (
          <p className="dashboard-card__hint usage-kpi-hint">暂无用量数据</p>
        )}
      </Card>
      {overview && (
        <>
          <Row gutter={[20, 20]} className="dashboard-charts-row">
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
            <Col xs={24} xl={9}>
              <Card
                className="dashboard-card dashboard-chart-card"
                title="每日请求数"
                extra={
                  <span className="dashboard-chart-card__hint">
                    按 UTC 日统计
                  </span>
                }
              >
                <RequestTrendChart points={periodDays} />
              </Card>
            </Col>
          </Row>
          <Row gutter={[20, 20]} className="dashboard-charts-row">
            <Col xs={24} xl={12}>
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
          </Row>
        </>
      )}
      <Row gutter={[20, 20]} className="dashboard-row">
        <Col xs={24} lg={12}>
          <Card className="dashboard-card" title="快捷入口">
            <Space wrap size={12}>
              <Button
                type="primary"
                icon={<KeyOutlined aria-hidden="true" />}
                onClick={openChangePassword}
              >
                修改密码
              </Button>
              {isSuperAdmin && (
                <Button
                  icon={<SafetyCertificateOutlined aria-hidden="true" />}
                  onClick={() => navigate('/admin-users')}
                >
                  管理员账号管理
                  <ArrowRightOutlined aria-hidden="true" />
                </Button>
              )}
            </Space>
            <p className="dashboard-card__hint">
              所有管理员均可修改本人密码，成功后保持当前登录会话。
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
      <Card className="dashboard-card dashboard-activity" title="最近活动">
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="暂无最近操作记录"
        />
        <p className="dashboard-activity__hint">
          操作审计暂未接入，接入后将在此展示最近活动，当前不展示任何模拟数据。
        </p>
      </Card>
      <Alert
        className="dashboard-alert"
        type="info"
        showIcon
        message="运营管理端建设中"
        description="当前版本已开放登录、管理员账号管理与基础框架，租户、渠道、计费及用量分析等模块将陆续上线。"
      />
    </PageContainer>
  );
}
