import { Card } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ReportTab } from './usage/ReportTab';

export function BillsPage() {
  return (
    <PageContainer
      title="用量账单"
      subtitle="按 Key 或模型查看周期用量与消费汇总"
    >
      <Card className="portal-card">
        <ReportTab />
      </Card>
    </PageContainer>
  );
}
