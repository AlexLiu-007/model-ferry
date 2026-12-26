import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ModelAliasesTab } from './ModelAliasesTab';
import { PricesTab } from './PricesTab';
import { RouteTargetsTab } from './RouteTargetsTab';
import { UsageMappingsTab } from './UsageMappingsTab';
import { GroupsTab } from './GroupsTab';

export function ModelsPage() {
  return (
    <PageContainer
      title="模型与路由"
      subtitle="维护对外模型别名、路由目标、结构化价格、用量字段映射与分组倍率"
    >
      <Tabs
        items={[
          {
            key: 'aliases',
            label: '模型别名',
            children: <ModelAliasesTab />
          },
          {
            key: 'route-targets',
            label: '路由目标',
            children: <RouteTargetsTab />
          },
          { key: 'prices', label: '价格', children: <PricesTab /> },
          {
            key: 'usage-mappings',
            label: '用量字段映射',
            children: <UsageMappingsTab />
          },
          { key: 'groups', label: '分组', children: <GroupsTab /> }
        ]}
      />
    </PageContainer>
  );
}
