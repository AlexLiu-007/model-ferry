import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { BasicSettingsTab } from './BasicSettingsTab';
import { ConfigRevisionsTab } from './ConfigRevisionsTab';

export function SettingsPage() {
  return (
    <PageContainer
      title="系统设置"
      subtitle="维护平台基础设置并查看配置版本记录"
    >
      <Tabs
        items={[
          { key: 'basic', label: '基础设置', children: <BasicSettingsTab /> },
          {
            key: 'revisions',
            label: '配置版本',
            children: <ConfigRevisionsTab />
          }
        ]}
      />
    </PageContainer>
  );
}
