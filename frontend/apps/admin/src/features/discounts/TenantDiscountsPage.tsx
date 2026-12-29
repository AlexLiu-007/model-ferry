import { PageContainer } from '@model-ferry/shared-ui';
import { TenantDiscountsTab } from '../models/TenantDiscountsTab';

export function TenantDiscountsPage() {
  return (
    <PageContainer
      title="租户折扣"
      subtitle="按租户、模型、渠道与上游 Key 配置折扣，命中后优先于模型默认折扣"
    >
      <TenantDiscountsTab />
    </PageContainer>
  );
}
