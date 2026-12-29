import { PageContainer } from '@model-ferry/shared-ui';
import { ReportTab } from './ReportTab';

export function BillingReportsPage() {
  return (
    <PageContainer
      title="账单报表"
      subtitle="按租户、模型、渠道或 Key 维度汇总用量、成本与毛利"
    >
      <ReportTab />
    </PageContainer>
  );
}
