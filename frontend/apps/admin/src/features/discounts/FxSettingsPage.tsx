import { PageContainer } from '@model-ferry/shared-ui';
import { FxSettingsTab } from '../settings/FxSettingsTab';

export function FxSettingsPage() {
  return (
    <PageContainer
      title="汇率设置"
      subtitle="配置美元定价模型的汇率来源、刷新周期与加价规则"
    >
      <FxSettingsTab />
    </PageContainer>
  );
}
