import { ReloadOutlined } from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Popconfirm,
  Table
} from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  getDlqEntries,
  getSystemDashboard,
  getSystemHealth,
  replayDlqEntries,
  type DlqEntry
} from '../../api/system';
import { SystemDashboardCharts } from './SystemDashboardCharts';

export function SystemHealthPage() {
  const { message } = App.useApp();
  const healthQuery = useQuery({
    queryKey: ['system-health'],
    queryFn: getSystemHealth,
    refetchInterval: 30000
  });
  const dashboardQuery = useQuery({
    queryKey: ['system-dashboard'],
    queryFn: getSystemDashboard,
    refetchInterval: 30000
  });
  const dlqQuery = useQuery({
    queryKey: ['system-dlq'],
    queryFn: getDlqEntries,
    refetchInterval: 30000
  });
  const health = healthQuery.data;
  const dashboard = dashboardQuery.data;

  const handleReplay = async (ids?: string[]) => {
    try {
      const result = await replayDlqEntries(ids);
      message.success(
        `重放完成：成功 ${result.replayed}，跳过 ${result.skipped}，失败 ${result.failed}`
      );
      await dlqQuery.refetch();
    } catch {
      message.error('DLQ 重放失败');
    }
  };

  const handleRefresh = () => {
    void healthQuery.refetch();
    void dashboardQuery.refetch();
    void dlqQuery.refetch();
  };

  return (
    <PageContainer
      title="运维监控"
      subtitle="Worker 消费、队列积压、依赖状态与 PostgreSQL 连接数的固定监控看板"
      extra={
        <Button
          icon={<ReloadOutlined />}
          onClick={handleRefresh}
          loading={
            healthQuery.isFetching ||
            dashboardQuery.isFetching ||
            dlqQuery.isFetching
          }
        >
          刷新
        </Button>
      }
    >
      {healthQuery.isError ? (
        <Alert
          type="error"
          showIcon
          style={{ marginBottom: 16 }}
          message="运维监控状态加载失败"
          description="请检查 mf-api 服务与权限（仅超级管理员可访问）。"
        />
      ) : null}
      {health ? (
        <Alert
          type={health.status === 'ok' ? 'success' : 'warning'}
          showIcon
          style={{ marginBottom: 16 }}
          message={
            health.status === 'ok'
              ? '平台运行正常'
              : '平台处于降级状态，请检查下方监控图表'
          }
          description={`最近刷新 ${formatDateTimeShanghai(new Date().toISOString())} · 固定展示最近 6 小时`}
        />
      ) : null}
      {dashboard && !dashboard.available ? (
        <Alert
          type="warning"
          showIcon
          style={{ marginBottom: 16 }}
          message="监控数据暂不可用"
          description="无法从 Prometheus 获取 Worker 指标，请检查 monitoring 命名空间中的 Prometheus 服务。"
        />
      ) : null}

      <SystemDashboardCharts
        stats={dashboard?.stats ?? []}
        charts={dashboard?.charts ?? []}
        loading={dashboardQuery.isLoading}
      />

      <Card
        size="small"
        style={{ marginTop: 16 }}
        title={`Worker 死信队列（${dlqQuery.data?.total ?? 0}）`}
        extra={
          <Button
            size="small"
            onClick={() => void handleReplay()}
            disabled={(dlqQuery.data?.items.length ?? 0) === 0}
          >
            重放全部可重放
          </Button>
        }
      >
        <Table<DlqEntry>
          rowKey="id"
          size="small"
          loading={dlqQuery.isFetching}
          dataSource={dlqQuery.data?.items ?? []}
          pagination={false}
          locale={{ emptyText: '暂无死信事件' }}
          scroll={{ x: 900 }}
          columns={[
            { title: 'DLQ ID', dataIndex: 'id', key: 'id', width: 160 },
            { title: '请求 ID', dataIndex: 'request_id', key: 'request_id' },
            {
              title: '错误类型',
              dataIndex: 'error_kind',
              key: 'error_kind',
              width: 130
            },
            { title: '错误', dataIndex: 'error', key: 'error', ellipsis: true },
            {
              title: '重放次数',
              dataIndex: 'replay_count',
              key: 'replay_count',
              width: 90
            },
            {
              title: '失败时间',
              dataIndex: 'failed_at',
              key: 'failed_at',
              width: 170
            },
            {
              title: '操作',
              key: 'actions',
              width: 100,
              render: (_, row) => (
                <Popconfirm
                  title="确认将该死信事件重放到用量事件流？"
                  onConfirm={() => void handleReplay([row.id])}
                  disabled={!row.replayable}
                >
                  <Button
                    type="link"
                    size="small"
                    disabled={!row.replayable}
                  >
                    重放
                  </Button>
                </Popconfirm>
              )
            }
          ]}
        />
      </Card>
    </PageContainer>
  );
}
