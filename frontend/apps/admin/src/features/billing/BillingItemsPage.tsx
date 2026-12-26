import { PageContainer } from '@model-ferry/shared-ui';
import { BillingItemsTab } from './BillingItemsTab';

export function BillingItemsPage() {
  return (
    <PageContainer
      title="计费项"
      subtitle="维护计量项目录、启停状态及各协议用量映射"
    >
      <BillingItemsTab />
    </PageContainer>
  );
}
