import { PageContainer } from '@model-ferry/shared-ui';
import { RequestsTab } from './RequestsTab';

export function UsageLogsPage() {
  return (
    <PageContainer title="用量日志" subtitle="查看网关请求明细">
      <RequestsTab />
    </PageContainer>
  );
}
