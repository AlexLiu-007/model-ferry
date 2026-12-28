import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { GroupsTab } from './GroupsTab';
import { ModelAliasesTab } from './ModelAliasesTab';
import { ModelDiscountsTab } from './ModelDiscountsTab';
import { TenantDiscountsTab } from './TenantDiscountsTab';

export function ModelsPage() {
  return (
    <PageContainer
      title="模型管理"
      subtitle="维护模型接入、模型默认折扣、租户专属折扣与租户分组倍率"
    >
      <Tabs
        items={[
          {
            key: 'aliases',
            label: '模型别名',
            children: <ModelAliasesTab />
          },
          {
            key: 'model-discounts',
            label: '模型折扣',
            children: <ModelDiscountsTab />
          },
          {
            key: 'tenant-discounts',
            label: '租户专属折扣',
            children: <TenantDiscountsTab />
          },
          {
            key: 'groups',
            label: '租户分组',
            children: <GroupsTab />
          }
        ]}
      />
    </PageContainer>
  );
}
