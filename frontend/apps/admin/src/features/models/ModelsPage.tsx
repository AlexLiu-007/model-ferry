import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { usePermissions } from '../../auth/usePermissions';
import { ModelAliasesTab } from './ModelAliasesTab';
import { ModelDiscountsTab } from './ModelDiscountsTab';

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
      <Tabs
        items={[
          {
            key: 'aliases',
            label: '模型别名',
            children: <ModelAliasesTab />
          },
          ...(can('model_discount:read')
            ? [
                {
                  key: 'model-discounts',
                  label: '模型折扣',
                  children: <ModelDiscountsTab />
                }
              ]
            : [])
        ]}
      />
    </PageContainer>
  );
}
