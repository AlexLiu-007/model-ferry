import { Tabs } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { ReportTab } from './ReportTab';
import { RequestsTab } from './RequestsTab';

export function UsageLogsPage() {
  return (
    <PageContainer
      title="用量日志"
      subtitle="查看网关请求明细与按维度汇总的账单报表"
    >
      <Tabs
        items={[
          { key: 'requests', label: '请求日志', children: <RequestsTab /> },
          { key: 'reports', label: '账单报表', children: <ReportTab /> }
        ]}
      />
    </PageContainer>
  );
}
