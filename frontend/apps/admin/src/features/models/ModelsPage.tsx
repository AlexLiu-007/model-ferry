import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ModelAliasesTab } from './ModelAliasesTab';
import { ModelDiscountsTab } from './ModelDiscountsTab';

export function ModelsPage() {
  return (
    <PageContainer
      title="模型管理"
      subtitle="维护模型接入与模型默认折扣"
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
          }
        ]}
      />
    </PageContainer>
  );
}
