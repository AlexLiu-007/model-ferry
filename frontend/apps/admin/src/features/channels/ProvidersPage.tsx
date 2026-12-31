import { PageContainer } from '@model-ferry/shared-ui';
import { usePermissions } from '../../auth/usePermissions';
import { ProvidersTab } from './ProvidersTab';

export function ProvidersPage() {
  const { can } = usePermissions();
  return (
    <PageContainer
      title="供应商"
      subtitle={
        can('provider:manage')
          ? '维护模型供应商目录，供模型别名与能力配置引用'
          : '查看模型供应商目录'
      }
    >
      <ProvidersTab />
    </PageContainer>
  );
}
