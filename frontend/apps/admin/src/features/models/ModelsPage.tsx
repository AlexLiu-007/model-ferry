import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ModelAliasesTab } from './ModelAliasesTab';
import { UsageMappingsTab } from './UsageMappingsTab';
import { GroupsTab } from './GroupsTab';

export function ModelsPage() {
  return (
    <PageContainer
      title="模型管理"
      subtitle="维护模型接入（别名/归属方/状态）、上架状态、用量映射与分组倍率；价格配置在列表操作列"
    >
      <Tabs
        items={[
          {
            key: 'aliases',
            label: '模型别名',
            children: <ModelAliasesTab />
          },
          {
            key: 'usage-mappings',
            label: '用量映射',
            children: <UsageMappingsTab />
          },
          { key: 'groups', label: '分组', children: <GroupsTab /> }
        ]}
      />
    </PageContainer>
  );
}
