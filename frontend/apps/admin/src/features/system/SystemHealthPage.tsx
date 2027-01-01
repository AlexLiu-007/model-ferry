import {
  ApiOutlined,
  DatabaseOutlined,
  FieldTimeOutlined,
  HddOutlined,
  ReloadOutlined
} from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Col,
  Descriptions,
  Popconfirm,
  Row,
  Statistic,
  Table,
  Tag
} from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  getDlqEntries,
  getSystemHealth,
  replayDlqEntries,
  type DlqEntry
} from '../../api/system';

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  const units = ['B', 'KB', 'MB', 'GB'];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

function formatAge(seconds?: number | null): string {
  if (seconds === null || seconds === undefined) {
    return '—';
  }
  if (seconds < 60) {
    return `${Math.round(seconds)} 秒`;
  }
  if (seconds < 3600) {
    return `${(seconds / 60).toFixed(1)} 分钟`;
  }
  return `${(seconds / 3600).toFixed(1)} 小时`;
}

export function SystemHealthPage() {
  const { message } = App.useApp();
  const query = useQuery({
    queryKey: ['system-health'],
    queryFn: getSystemHealth,
    refetchInterval: 15000
  });
  const dlqQuery = useQuery({
    queryKey: ['system-dlq'],
    queryFn: getDlqEntries,
    refetchInterval: 30000
  });
  const health = query.data;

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

  return (
    <PageContainer
      title="运维监控"
      subtitle="Worker 消费、PostgreSQL 连接、Redis 请求 ID 容量与周期任务状态"
      extra={
        <div style={{ display: 'flex', gap: 8 }}>
          <Button
            icon={<ReloadOutlined />}
            onClick={() => void query.refetch()}
            loading={query.isFetching}
          >
            刷新
          </Button>
        </div>
      }
    >
      {query.isError ? (
        <Alert
          type="error"
          showIcon
          style={{ marginBottom: 16 }}
          message="运维监控摘要加载失败"
          description="请检查 mf-api 服务与权限（仅超级管理员可访问）。"
        />
      ) : null}
      {health ? (
        <>
          <Alert
            type={health.status === 'ok' ? 'success' : 'warning'}
            showIcon
            style={{ marginBottom: 16 }}
            message={
              health.status === 'ok'
                ? '平台运行正常'
                : '平台处于降级状态，请检查下方依赖状态'
            }
            description={`最近刷新 ${formatDateTimeShanghai(new Date().toISOString())}`}
          />

          <Row gutter={[16, 16]}>
            <Col xs={24} md={6}>
              <Card
                title={
                  <span>
                    <ApiOutlined aria-hidden="true" /> Worker 消费
                  </span>
                }
                size="small"
              >
                <Descriptions column={1} size="small">
                  <Descriptions.Item label="状态">
                    {!health.worker.available ? (
                      <Tag color="default">Prometheus 不可用</Tag>
                    ) : health.worker.healthy ? (
                      <Tag color="success">健康</Tag>
                    ) : (
                      <Tag color="error">异常</Tag>
                    )}
                  </Descriptions.Item>
                  <Descriptions.Item label="循环心跳延迟">
                    {formatAge(health.worker.heartbeat_age_secs)}
                  </Descriptions.Item>
                  <Descriptions.Item label="Stream Lag">
                    {health.worker.stream_lag ?? '—'}
                  </Descriptions.Item>
                  <Descriptions.Item label="Pending / DLQ">
                    {health.worker.stream_pending ?? '—'} /{' '}
                    {health.worker.dlq_length ?? '—'}
                  </Descriptions.Item>
                  <Descriptions.Item label="最近落库">
                    {formatAge(health.worker.last_persist_age_secs)}
                  </Descriptions.Item>
                </Descriptions>
              </Card>
            </Col>
            <Col xs={24} md={6}>
              <Card
                title={
                  <span>
                    <DatabaseOutlined aria-hidden="true" /> PostgreSQL
                  </span>
                }
                size="small"
              >
                <Row gutter={16}>
                  <Col span={12}>
                    <Statistic
                      title="当前连接"
                      value={health.database.total_connections ?? 0}
                      suffix={`/ ${health.database.max_connections ?? '—'}`}
                    />
                  </Col>
                  <Col span={12}>
                    <Statistic
                      title="API 连接池"
                      value={health.database.pool.size}
                      suffix={`空闲 ${health.database.pool.idle}`}
                    />
                  </Col>
                </Row>
                <div style={{ marginTop: 12 }}>
                  <Tag color={health.database.up ? 'success' : 'error'}>
                    {health.database.up ? '数据库可用' : '数据库不可用'}
                  </Tag>
                  {(health.database.states ?? []).map((item) => (
                    <Tag key={item.state}>
                      {item.state}: {item.count}
                    </Tag>
                  ))}
                </div>
              </Card>
            </Col>
            <Col xs={24} md={6}>
              <Card
                title={
                  <span>
                    <HddOutlined aria-hidden="true" /> Redis 请求 ID 容量
                  </span>
                }
                size="small"
              >
                <Row gutter={16}>
                  <Col span={12}>
                    <Statistic
                      title="当前 DB 键数"
                      value={health.redis.keys}
                    />
                  </Col>
                  <Col span={12}>
                    <Statistic
                      title="Redis 内存"
                      value={formatBytes(health.redis.used_memory_bytes)}
                    />
                  </Col>
                </Row>
                <div style={{ marginTop: 12 }}>
                  <Tag color={health.redis.up ? 'success' : 'error'}>
                    {health.redis.up ? 'Redis 可用' : 'Redis 不可用'}
                  </Tag>
                  <Tag color={health.redis.capacity_exceeded ? 'warning' : 'default'}>
                    阈值 {health.redis.alert_threshold.toLocaleString()}
                  </Tag>
                </div>
              </Card>
            </Col>
            <Col xs={24} md={6}>
              <Card
                title={
                  <span>
                    <FieldTimeOutlined aria-hidden="true" /> 周期任务
                  </span>
                }
                size="small"
              >
                <Descriptions column={1} size="small">
                  <Descriptions.Item label="FX 最近成功">
                    {formatAge(health.worker.fx_last_success_age_secs)}
                  </Descriptions.Item>
                  <Descriptions.Item label="对账最近成功">
                    {formatAge(health.worker.reconcile_last_success_age_secs)}
                  </Descriptions.Item>
                  <Descriptions.Item label="Worker Redis / DB">
                    <Tag color={health.worker.redis_up ? 'success' : 'error'}>
                      Redis {health.worker.redis_up ? '正常' : '异常'}
                    </Tag>
                    <Tag color={health.worker.db_up ? 'success' : 'error'}>
                      DB {health.worker.db_up ? '正常' : '异常'}
                    </Tag>
                  </Descriptions.Item>
                </Descriptions>
              </Card>
            </Col>
          </Row>

          <Card
            size="small"
            style={{ marginTop: 16 }}
            title={`Worker DLQ（${dlqQuery.data?.total ?? 0}）`}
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
                { title: '错误类型', dataIndex: 'error_kind', key: 'error_kind', width: 130 },
                { title: '错误', dataIndex: 'error', key: 'error', ellipsis: true },
                { title: '重放次数', dataIndex: 'replay_count', key: 'replay_count', width: 90 },
                { title: '失败时间', dataIndex: 'failed_at', key: 'failed_at', width: 170 },
                {
                  title: '操作',
                  key: 'actions',
                  width: 100,
                  render: (_, row) => (
                    <Popconfirm
                      title="确认将该 DLQ 事件重放到 usage stream？"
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

        </>
      ) : null}
    </PageContainer>
  );
}
