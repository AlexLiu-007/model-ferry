import { PageContainer } from '@model-ferry/shared-ui';
import { usePermissions } from '../../auth/usePermissions';
import { ModelAliasesTab } from './ModelAliasesTab';

export function ModelsPage() {
  const { can } = usePermissions();
  return (
    <PageContainer
      title="模型管理"
      subtitle={
        can('model:manage')
          ? '维护模型接入、版本、路由与价格配置'
          : '查看模型目录与维护模型默认折扣、价格配置'
      }
    >
      <ModelAliasesTab />
    </PageContainer>
  );
}
