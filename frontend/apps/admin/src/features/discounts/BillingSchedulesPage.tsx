import { PageContainer } from '@model-ferry/shared-ui';
import { SchedulesTab } from '../settings/SchedulesTab';

export function BillingSchedulesPage() {
  return (
    <PageContainer
      title="时段规则"
      subtitle="配置分时计费规则，供模型价格按日期与时间段启用"
    >
      <SchedulesTab />
    </PageContainer>
  );
}
