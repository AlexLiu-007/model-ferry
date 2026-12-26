import { PageContainer } from '@model-ferry/shared-ui';
import { ChannelsTab } from './ChannelsTab';

export function ChannelsPage() {
  return (
    <PageContainer
      title="渠道管理"
      subtitle="维护上游渠道与渠道密钥池；密钥仅加密存储且只显示末 4 位"
    >
      <ChannelsTab />
    </PageContainer>
  );
}
