import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ModelAliasesTab } from './ModelAliasesTab';
import { PricesTab } from './PricesTab';
import { GroupsTab } from './GroupsTab';

export function ModelsPage() {
  return (
    <PageContainer
      title="模型与路由"
      subtitle="维护对外模型别名、路由目标、结构化价格与分组倍率"
    >
      <Tabs
        items={[
          {
            key: 'aliases',
            label: '模型别名',
            children: <ModelAliasesTab />
          },
          { key: 'prices', label: '价格', children: <PricesTab /> },
          { key: 'groups', label: '分组', children: <GroupsTab /> }
        ]}
      />
    </PageContainer>
  );
}
