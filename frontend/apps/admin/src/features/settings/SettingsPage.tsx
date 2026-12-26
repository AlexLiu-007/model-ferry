import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { BillingItemsTab } from '../billing/BillingItemsTab';
import { ProvidersTab } from '../channels/ProvidersTab';
import { BasicSettingsTab } from './BasicSettingsTab';
import { ConfigRevisionsTab } from './ConfigRevisionsTab';
import { FxSettingsTab } from './FxSettingsTab';
import { SchedulesTab } from './SchedulesTab';

export function SettingsPage() {
  return (
    <PageContainer
      title="系统设置"
      subtitle="维护平台基础设置、计费项、供应商、汇率与计费、时段规则及配置版本记录"
    >
      <Tabs
        items={[
          { key: 'basic', label: '基础设置', children: <BasicSettingsTab /> },
          {
            key: 'billing-items',
            label: '计费项',
            children: <BillingItemsTab />
          },
          {
            key: 'providers',
            label: '供应商',
            children: <ProvidersTab />
          },
          {
            key: 'fx',
            label: '汇率与计费',
            children: <FxSettingsTab />
          },
          {
            key: 'schedules',
            label: '时段规则',
            children: <SchedulesTab />
          },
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
