import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ChannelsTab } from './ChannelsTab';
import { ProvidersTab } from './ProvidersTab';

export function ChannelsPage() {
  return (
    <PageContainer
      title="渠道管理"
      subtitle="维护上游供应商、渠道与渠道密钥池；密钥仅加密存储且只显示末 4 位"
    >
      <Tabs
        items={[
          { key: 'channels', label: '渠道', children: <ChannelsTab /> },
          { key: 'providers', label: '供应商', children: <ProvidersTab /> }
        ]}
      />
    </PageContainer>
  );
}
