import {
  ArrowRightOutlined,
  CheckCircleFilled,
  KeyOutlined,
  SafetyCertificateOutlined
} from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import { Alert, Button, Card, Col, Empty, Row, Space, Tag } from 'antd';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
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

dayjs.extend(utc);

export function DashboardOverview() {
  const { user } = useAuth();
  const { openChangePassword } = useChangePassword();
  const navigate = useNavigate();
  const displayName = user
    ? formatDisplayName(user.display_name, user.username)
    : '';
  const today = dayjs().format('YYYY年M月D日 dddd');
  const isSuperAdmin = user?.role === 'super_admin';
  const roleLabel = isSuperAdmin ? '超级管理员' : '管理员';
  const accountStatus = user?.status === 'disabled' ? '已停用' : '正常';

  const overviewEnd = dayjs.utc().endOf('day');
  const overviewFrom = overviewEnd
    .subtract(6, 'day')
    .startOf('day')
    .toISOString();
  const overviewTo = `${overviewEnd.toISOString().slice(0, -1)}999Z`;
  const usageQuery = useQuery({
    queryKey: ['usage-overview', overviewFrom, overviewTo],
    queryFn: () => getUsageOverview({ from: overviewFrom, to: overviewTo })
  });
  const overview = usageQuery.data;
  const hasUsage = (overview?.requests ?? 0) > 0;
  const usageItems = [
    { label: '请求数', value: formatInteger(overview?.requests ?? 0) },
    { label: '总 Token', value: formatInteger(overview?.total_tokens ?? 0) },
    { label: '成本', value: formatMicroAmount(overview?.cost_micro ?? 0) },
    {
      label: '毛利',
      value: formatMicroAmount(overview?.profit_micro ?? 0)
    },
    {
      label: '成功率',
      value: formatSuccessRate(overview?.success_rate ?? 0)
    },
    { label: '平均首包', value: `${overview?.avg_ttft_ms ?? 0} ms` }
  ];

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
        title="用量概览（近 7 天）"
        extra={<span className="dashboard-usage__range">UTC 日界</span>}
      >
        <Row gutter={[16, 16]} className="usage-kpi-grid">
          {usageItems.map((item) => (
            <Col xs={12} sm={8} xl={4} key={item.label}>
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
