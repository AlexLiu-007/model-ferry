import { useQuery } from '@tanstack/react-query';
import { Card, Col, Row, Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { getUsageOverview } from '../api/usage';
import { ReportTab } from './usage/ReportTab';
import { RequestsTab } from './usage/RequestsTab';
import {
  formatInteger,
  formatMicroAmount,
  formatSuccessRate
} from './usage/format';

export function UsagePage() {
  const overviewQuery = useQuery({
    queryKey: ['usage-overview', '7d'],
    queryFn: () => getUsageOverview()
  });
  const overview = overviewQuery.data;
  const hasUsage = (overview?.requests ?? 0) > 0;
  const items = [
    { label: '请求数', value: formatInteger(overview?.requests ?? 0) },
    { label: '总 Token', value: formatInteger(overview?.total_tokens ?? 0) },
    { label: '成本', value: formatMicroAmount(overview?.cost_micro ?? 0) },
    {
      label: '成功率',
      value: formatSuccessRate(overview?.success_rate ?? 0)
    },
    { label: '平均首包', value: `${overview?.avg_ttft_ms ?? 0} ms` }
  ];

  return (
    <PageContainer
      title="用量与账单"
      subtitle="查看当前可见的请求明细与按 Key 汇总的账单"
    >
      <Card className="portal-card portal-usage-card" title="近 7 天用量">
        <Row gutter={[16, 16]}>
          {items.map((item) => (
            <Col xs={12} md={8} xl={4} key={item.label}>
              <div className="usage-kpi-item">
                <span className="usage-kpi-label">{item.label}</span>
                <strong className="usage-kpi-value">{item.value}</strong>
              </div>
            </Col>
          ))}
        </Row>
        {!hasUsage && <p className="usage-kpi-hint">暂无用量数据</p>}
      </Card>
      <Tabs
        items={[
          { key: 'requests', label: '请求日志', children: <RequestsTab /> },
          {
            key: 'reports',
            label: '账单（按 Key）',
            children: <ReportTab />
          }
        ]}
      />
    </PageContainer>
  );
}
