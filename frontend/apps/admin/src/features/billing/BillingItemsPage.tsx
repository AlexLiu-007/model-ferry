import { PageContainer } from '@model-ferry/shared-ui';
import { BillingItemsTab } from './BillingItemsTab';

export function BillingItemsPage() {
  return (
    <PageContainer
      title="计费项"
      subtitle="维护计量项目录：编码、名称、单位、分类、描述与启停状态"
    >
      <BillingItemsTab />
    </PageContainer>
  );
}
