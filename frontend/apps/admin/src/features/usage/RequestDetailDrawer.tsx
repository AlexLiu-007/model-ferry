import { useQuery } from '@tanstack/react-query';
import { Alert, Descriptions, Drawer, Table, Tag, type TableProps } from 'antd';
import {
  getUsageRequest,
  type UsageAttemptItem,
  type UsageRequestDetail
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import {
  formatDateTime,
  formatMicroAmount,
  STATUS_META
} from './format';

interface RequestDetailDrawerProps {
  requestId: string | null;
  onClose: () => void;
}

const attemptColumns: TableProps<UsageAttemptItem>['columns'] = [
  { title: '尝试', dataIndex: 'attempt_index', key: 'attempt_index', width: 64 },
  {
    title: '渠道',
    dataIndex: 'channel_name',
    key: 'channel_name',
    render: (value: string) => value || '—'
  },
  { title: '上游模型', dataIndex: 'upstream_model', key: 'upstream_model' },
  {
    title: '状态',
    dataIndex: 'status',
    key: 'status',
    render: (value: UsageAttemptItem['status']) => (
      <Tag color={value === 'success' ? 'green' : 'red'}>
        {value === 'success' ? '成功' : '失败'}
      </Tag>
    )
  },
  {
    title: '错误分类',
    dataIndex: 'error_class',
    key: 'error_class',
    render: (value: string | null) => value || '—'
  },
  {
    title: 'HTTP',
    dataIndex: 'http_status',
    key: 'http_status',
    render: (value: number | null) => value ?? '—'
  },
  { title: '提示 Token', dataIndex: 'prompt_tokens', key: 'prompt_tokens' },
  {
    title: '补全 Token',
    dataIndex: 'completion_tokens',
    key: 'completion_tokens'
  },
  { title: '总 Token', dataIndex: 'total_tokens', key: 'total_tokens' },
  {
    title: '成本',
    dataIndex: 'cost_micro',
    key: 'cost_micro',
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '首包',
    dataIndex: 'ttft_ms',
    key: 'ttft_ms',
    render: (value: number | null) => (value === null ? '—' : `${value} ms`)
  },
  {
    title: '耗时',
    dataIndex: 'duration_ms',
    key: 'duration_ms',
    render: (value: number) => `${value} ms`
  },
  {
    title: '错误信息',
    dataIndex: 'error_message',
    key: 'error_message',
    ellipsis: true,
    render: (value: string) => value || '—'
  },
  {
    title: '时间',
    dataIndex: 'created_at',
    key: 'created_at',
    render: (value: string) => formatDateTime(value)
  }
];

const renderJson = (value: unknown): string => {
  try {
    return JSON.stringify(value ?? null, null, 2);
  } catch {
    return '—';
  }
};

const DetailBody = ({ detail }: { detail: UsageRequestDetail }) => {
  const statusMeta = STATUS_META[detail.status];
  return (
    <div>
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label="请求 ID" span={2}>
          {detail.request_id}
        </Descriptions.Item>
        <Descriptions.Item label="租户">{detail.tenant_name}</Descriptions.Item>
        <Descriptions.Item label="模型">{detail.model}</Descriptions.Item>
        <Descriptions.Item label="Key">
          {detail.key_prefix || '—'}
          {detail.key_name ? ` · ${detail.key_name}` : ''}
        </Descriptions.Item>
        <Descriptions.Item label="渠道">
          {detail.channel_name || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="状态">
          <Tag color={statusMeta.color}>{statusMeta.label}</Tag>
        </Descriptions.Item>
        <Descriptions.Item label="错误分类">
          {detail.error_class ?? '—'}
        </Descriptions.Item>
        <Descriptions.Item label="HTTP 状态">
          {detail.http_status ?? '—'}
        </Descriptions.Item>
        <Descriptions.Item label="币种">{detail.currency}</Descriptions.Item>
        <Descriptions.Item label="预估">{detail.estimated ? '是' : '否'}</Descriptions.Item>
        <Descriptions.Item label="尝试次数">
          {detail.attempt_count}
        </Descriptions.Item>
        <Descriptions.Item label="提示 Token">
          {detail.prompt_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="补全 Token">
          {detail.completion_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="缓存命中 Token">
          {detail.cached_input_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="缓存写入 Token">
          {detail.cache_write_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="推理 Token">
          {detail.reasoning_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="总 Token">
          {detail.total_tokens}
        </Descriptions.Item>
        <Descriptions.Item label="成本">
          {formatMicroAmount(detail.cost_micro)}
        </Descriptions.Item>
        <Descriptions.Item label="上游成本">
          {formatMicroAmount(detail.upstream_cost_micro)}
        </Descriptions.Item>
        <Descriptions.Item label="首包">
          {detail.ttft_ms === null ? '—' : `${detail.ttft_ms} ms`}
        </Descriptions.Item>
        <Descriptions.Item label="耗时">
          {detail.duration_ms} ms
        </Descriptions.Item>
        <Descriptions.Item label="错误信息" span={2}>
          {detail.error_message || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="创建时间" span={2}>
          {formatDateTime(detail.created_at)}
        </Descriptions.Item>
        <Descriptions.Item label="价格快照" span={2}>
          <pre className="usage-json">{renderJson(detail.price_snapshot)}</pre>
        </Descriptions.Item>
        <Descriptions.Item label="原始用量" span={2}>
          <pre className="usage-json">{renderJson(detail.raw_usage)}</pre>
        </Descriptions.Item>
      </Descriptions>
      <h3 className="usage-drawer__section-title">上游尝试</h3>
      <Table<UsageAttemptItem>
        rowKey="attempt_index"
        size="small"
        columns={attemptColumns}
        dataSource={detail.attempts}
        pagination={false}
        scroll={{ x: 1280 }}
        locale={{ emptyText: '暂无上游尝试' }}
      />
    </div>
  );
};

export function RequestDetailDrawer({
  requestId,
  onClose
}: RequestDetailDrawerProps) {
  const detailQuery = useQuery({
    queryKey: ['usage-request', requestId],
    queryFn: () => getUsageRequest(requestId ?? ''),
    enabled: requestId !== null
  });

  const detailError = detailQuery.isError
    ? describeApiError(detailQuery.error, '加载请求详情失败')
    : null;

  return (
    <Drawer
      open={requestId !== null}
      title={requestId ? `请求详情 · ${requestId}` : '请求详情'}
      width={1120}
      onClose={onClose}
      destroyOnHidden
    >
      {detailError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={detailError.message}
          description={detailError.description}
        />
      )}
      {detailQuery.data && <DetailBody detail={detailQuery.data} />}
    </Drawer>
  );
}
