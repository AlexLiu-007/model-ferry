import { Card } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { RequestsTab } from './usage/RequestsTab';

export function RequestsPage() {
  return (
    <PageContainer
      title="请求日志"
      subtitle="检索每一次模型调用，查看 Token、缓存、耗时与错误详情"
    >
      <Card className="portal-card request-log-card">
        <RequestsTab />
      </Card>
    </PageContainer>
  );
}
