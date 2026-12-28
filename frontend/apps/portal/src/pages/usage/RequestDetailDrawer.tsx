import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Collapse,
  Drawer,
  Table,
  Tag,
  type TableProps
} from 'antd';
import {
  getUsageRequest,
  type UsageAttemptItem,
  type UsageRequestDetail
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import { KeyLabel } from './KeyLabel';
import {
  formatDateTime,
  formatInteger,
  formatMicroAmount,
  formatSaleDiscount,
  STATUS_META,
  totalCacheTokens
} from './format';

interface RequestDetailDrawerProps {
  requestId: string | null;
  onClose: () => void;
}

const attemptColumns: TableProps<UsageAttemptItem>['columns'] = [
  {
    title: '尝试',
    dataIndex: 'attempt_index',
    key: 'attempt_index',
    width: 48
  },
  {
    title: '渠道 / 上游模型',
    key: 'channel_model',
    width: 148,
    render: (_, record) => (
      <div className="request-detail__attempt-main">
        <span>{record.channel_name || '—'}</span>
        <small>{record.upstream_model || '—'}</small>
      </div>
    )
  },
  {
    title: '状态',
    dataIndex: 'status',
    key: 'status',
    width: 88,
    render: (value: UsageAttemptItem['status'], record) => (
      <span className="request-detail__attempt-status">
        <Tag color={value === 'success' ? 'green' : 'red'}>
          {value === 'success' ? '成功' : '失败'}
        </Tag>
        {record.http_status !== null && (
          <small>HTTP {record.http_status}</small>
        )}
      </span>
    )
  },
  {
    title: '输入 / 输出',
    key: 'tokens_io',
    align: 'right',
    width: 100,
    render: (_, record) => (
      <span title={`输入 ${formatInteger(record.prompt_tokens)} · 输出 ${formatInteger(record.completion_tokens)}`}>
        {formatInteger(record.prompt_tokens)} /{' '}
        {formatInteger(record.completion_tokens)}
      </span>
    )
  },
  {
    title: '缓存',
    key: 'cache_tokens',
    align: 'right',
    width: 64,
    render: (_, record) => (
      <span
        title={`缓存命中 ${formatInteger(record.cached_input_tokens)} · 缓存写入 ${formatInteger(record.cache_write_tokens)}`}
      >
        {formatInteger(totalCacheTokens(record))}
      </span>
    )
  },
  {
    title: '总 Tokens',
    dataIndex: 'total_tokens',
    key: 'total_tokens',
    align: 'right',
    width: 80,
    render: (value: number) => formatInteger(value)
  },
  {
    title: '耗时',
    key: 'duration',
    align: 'right',
    width: 84,
    render: (_, record) => (
      <span
        title={`首包 ${record.ttft_ms === null ? '—' : `${record.ttft_ms} ms`}`}
      >
        {record.duration_ms} ms
      </span>
    )
  },
  {
    title: '消费金额',
    dataIndex: 'cost_micro',
    key: 'cost_micro',
    align: 'right',
    width: 80,
    render: (value: number) => formatMicroAmount(value)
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
  const hasProblem =
    detail.status !== 'success' ||
    Boolean(detail.error_class) ||
    Boolean(detail.error_message);
  const failedAttempts = detail.attempts.filter(
    (attempt) =>
      attempt.status === 'error' ||
      Boolean(attempt.error_class) ||
      Boolean(attempt.error_message)
  );
  const ttftText =
    detail.ttft_ms === null ? '—' : `${detail.ttft_ms} ms`;

  return (
    <div className="request-detail">
      <section className="request-detail__summary">
        <div className="request-detail__headline">
          <div className="request-detail__identity">
            <div className="request-detail__model">{detail.model || '—'}</div>
            <div className="request-detail__sub">
              <Tag color={statusMeta.color}>{statusMeta.label}</Tag>
              {detail.estimated && <Tag>预估</Tag>}
              <span>{formatDateTime(detail.created_at)}</span>
            </div>
          </div>
          <div className="request-detail__cost">
            <span>消费金额</span>
            <strong>{formatMicroAmount(detail.cost_micro)}</strong>
            <small>{detail.currency}</small>
          </div>
        </div>
        <div className="request-detail__meta">
          <div className="request-detail__meta-item">
            <span>Key</span>
            <strong>
              <KeyLabel item={detail} />
            </strong>
          </div>
          <div className="request-detail__meta-item">
            <span>渠道</span>
            <strong title={detail.channel_name || '—'}>
              {detail.channel_name || '—'}
            </strong>
          </div>
          <div className="request-detail__meta-item">
            <span>生效折扣</span>
            <strong>
              {formatSaleDiscount(
                detail.sale_discount_bp,
                detail.sale_discount_source
              )}
            </strong>
          </div>
          <div className="request-detail__meta-item">
            <span>尝试次数</span>
            <strong>{detail.attempt_count}</strong>
          </div>
        </div>
      </section>

      <section className="request-detail__metrics">
        <div className="request-detail__metric">
          <span>总 Tokens</span>
          <strong>{formatInteger(detail.total_tokens)}</strong>
        </div>
        <div className="request-detail__metric">
          <span>输入 / 输出 Tokens</span>
          <strong>
            {formatInteger(detail.prompt_tokens)} /{' '}
            {formatInteger(detail.completion_tokens)}
          </strong>
        </div>
        <div className="request-detail__metric">
          <span>缓存命中 / 写入</span>
          <strong>
            {formatInteger(detail.cached_input_tokens)} /{' '}
            {formatInteger(detail.cache_write_tokens)}
          </strong>
        </div>
        <div className="request-detail__metric">
          <span>首包 / 耗时</span>
          <strong>
            {ttftText} / {detail.duration_ms} ms
          </strong>
        </div>
        {detail.reasoning_tokens > 0 && (
          <div className="request-detail__metric">
            <span>推理 Tokens</span>
            <strong>{formatInteger(detail.reasoning_tokens)}</strong>
          </div>
        )}
      </section>

      {hasProblem && (
        <Alert
          className="request-detail__alert"
          type={detail.status === 'error' ? 'error' : 'warning'}
          showIcon
          message={
            detail.error_class
              ? `错误分类：${detail.error_class}`
              : `${statusMeta.label}请求`
          }
          description={detail.error_message || undefined}
        />
      )}

      <section>
        <h3 className="usage-drawer__section-title">上游尝试</h3>
        <Table<UsageAttemptItem>
          rowKey="attempt_index"
          size="small"
          columns={attemptColumns}
          dataSource={detail.attempts}
          pagination={false}
          scroll={{ x: 680 }}
          locale={{ emptyText: '暂无上游尝试' }}
        />
        {failedAttempts.length > 0 && (
          <ul className="request-detail__attempt-errors">
            {failedAttempts.map((attempt) => (
              <li key={attempt.attempt_index}>
                <strong>尝试 {attempt.attempt_index}</strong>
                <span>
                  {[
                    attempt.error_class,
                    attempt.http_status !== null
                      ? `HTTP ${attempt.http_status}`
                      : null,
                    attempt.error_message
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <Collapse
        ghost
        size="small"
        className="request-detail__technical"
        items={[
          {
            key: 'technical',
            label: '技术详情（价格快照 / 原始用量 / 元信息）',
            children: (
              <div className="request-detail__technical-body">
                <div className="request-detail__technical-meta">
                  <span>
                    HTTP 状态 <strong>{detail.http_status ?? '—'}</strong>
                  </span>
                  <span>
                    错误分类 <strong>{detail.error_class ?? '—'}</strong>
                  </span>
                  <span>
                    预估 <strong>{detail.estimated ? '是' : '否'}</strong>
                  </span>
                </div>
                <div className="request-detail__json-block">
                  <span>价格快照</span>
                  <pre className="usage-json">
                    {renderJson(detail.price_snapshot)}
                  </pre>
                </div>
                <div className="request-detail__json-block">
                  <span>原始用量</span>
                  <pre className="usage-json">
                    {renderJson(detail.raw_usage)}
                  </pre>
                </div>
              </div>
            )
          }
        ]}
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
      width={820}
      onClose={onClose}
      destroyOnHidden
    >
      {detailError && (
        <Alert
          className="portal-error"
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
