import {
  ApiOutlined,
  CloudServerOutlined,
  PayCircleOutlined,
  ThunderboltOutlined
} from '@ant-design/icons';
import { Alert, Card, Col, Row, Statistic } from 'antd';
import dayjs from 'dayjs';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDisplayName, formatMetric } from '@model-ferry/shared-utils';
import { useAuth } from '../../auth/useAuth';

const metrics = [
  {
    key: 'requests',
    title: '请求数',
    icon: <ApiOutlined aria-hidden="true" />,
    tone: 'blue'
  },
  {
    key: 'tokens',
    title: 'Token',
    icon: <ThunderboltOutlined aria-hidden="true" />,
    tone: 'violet'
  },
  {
    key: 'cost',
    title: '成本',
    icon: <PayCircleOutlined aria-hidden="true" />,
    tone: 'amber'
  },
  {
    key: 'health',
    title: '渠道健康',
    icon: <CloudServerOutlined aria-hidden="true" />,
    tone: 'emerald'
  }
];

export function DashboardOverview() {
  const { user } = useAuth();
  const displayName = user
    ? formatDisplayName(user.display_name, user.username)
    : '';
  const today = dayjs().format('YYYY年M月D日 dddd');

  return (
    <PageContainer
      title={`欢迎回来，${displayName}`}
      subtitle={`${today} · 这里是 ModelFerry 运营概览`}
    >
      <Row gutter={[20, 20]}>
        {metrics.map((metric) => (
          <Col key={metric.key} xs={24} sm={12} xl={6}>
            <Card className="metric-card">
              <div className={`metric-icon metric-icon--${metric.tone}`}>
                {metric.icon}
              </div>
              <Statistic title={metric.title} value={formatMetric(undefined)} />
              <div className="metric-foot">暂无统计数据</div>
            </Card>
          </Col>
        ))}
      </Row>
      <Alert
        className="construction-alert"
        type="info"
        showIcon
        message="运营管理端建设中"
        description="当前版本已开放登录与基础框架，租户、渠道、计费及用量分析等模块将陆续上线。"
      />
    </PageContainer>
  );
}
