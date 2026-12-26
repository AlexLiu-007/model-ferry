import { useQuery } from '@tanstack/react-query';
import { Card, Col, Row, Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { getUsageOverview } from '../api/usage';
import { ReportTab } from './usage/ReportTab';
import { RequestsTab } from './usage/RequestsTab';
import {
  formatInteger,
  formatSuccessRate,
  shanghaiTodayRange
} from './usage/format';

export function UsagePage() {
  const today = shanghaiTodayRange();
  const overviewQuery = useQuery({
    queryKey: ['usage-overview', today.from, today.to],
    queryFn: () => getUsageOverview({ from: today.from, to: today.to })
  });
  const overview = overviewQuery.data;
  const hasUsage = (overview?.requests ?? 0) > 0;
  const items = [
    { label: '请求数', value: formatInteger(overview?.requests ?? 0) },
    { label: '总 Token', value: formatInteger(overview?.total_tokens ?? 0) },
    { label: '输入', value: formatInteger(overview?.prompt_tokens ?? 0) },
    {
      label: '输出',
      value: formatInteger(overview?.completion_tokens ?? 0)
    },
    {
      label: '缓存写入',
      value: formatInteger(overview?.cache_write_tokens ?? 0)
    },
    {
      label: '缓存命中',
      value: formatInteger(overview?.cached_input_tokens ?? 0)
    },
    {
      label: '成功率',
      value: formatSuccessRate(overview?.success_rate ?? 0)
    },
    { label: '平均首包', value: `${overview?.avg_ttft_ms ?? 0} ms` }
  ];

  return (
    <PageContainer
      title="仪表盘"
      subtitle="查看当前可见的请求明细与按 Key 汇总的账单"
    >
      <Card className="portal-card portal-usage-card" title="今日用量">
        <Row gutter={[16, 16]}>
          {items.map((item) => (
            <Col xs={12} md={6} xl={3} key={item.label}>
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
