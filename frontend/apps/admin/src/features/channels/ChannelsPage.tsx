import { PageContainer } from '@model-ferry/shared-ui';
import { usePermissions } from '../../auth/usePermissions';
import { ChannelsTab } from './ChannelsTab';

export function ChannelsPage() {
  const { can } = usePermissions();
  return (
    <PageContainer
      title="渠道管理"
      subtitle={
        can('channel:manage')
          ? '维护上游渠道与渠道密钥池；密钥仅加密存储且只显示末 4 位'
          : '查看上游渠道基础信息并维护渠道成本折扣'
      }
    >
      <ChannelsTab />
    </PageContainer>
  );
}
