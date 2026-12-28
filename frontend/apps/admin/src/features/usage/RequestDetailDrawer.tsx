import { useQuery } from '@tanstack/react-query';
import { Alert, Descriptions, Drawer, Table, Tag, type TableProps } from 'antd';
import {
  getUsageRequest,
  type UsageAttemptItem,
  type UsageRequestDetail,
  type UsageRequestItemDetail
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import { KeyLabel } from './KeyLabel';
import {
  formatDateTime,
  formatInteger,
  formatMicroAmount,
  formatMultiplierBp,
  formatRate,
  formatSaleDiscount,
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
    title: '上游首包',
    dataIndex: 'upstream_ttft_ms',
    key: 'upstream_ttft_ms',
    render: (value: number | null) => (value === null ? '—' : `${value} ms`)
  },
  {
    title: '排队',
    dataIndex: 'queue_ms',
    key: 'queue_ms',
    render: (value: number) => `${value} ms`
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
    title: '尝试性能',
    dataIndex: 'perf',
    key: 'perf',
    ellipsis: true,
    render: (value: unknown) => compactJson(value)
  },
  {
    title: '时间',
    dataIndex: 'created_at',
    key: 'created_at',
    render: (value: string) => formatDateTime(value)
  }
];

const hasJsonContent = (value: unknown): boolean => {
  if (value === null || value === undefined) {
    return false;
  }
  if (typeof value === 'string') {
    return value.trim() !== '';
  }
  if (Array.isArray(value)) {
    return value.length > 0;
  }
  if (typeof value === 'object') {
    return Object.keys(value as Record<string, unknown>).length > 0;
  }
  return true;
};

const renderJson = (value: unknown): string => {
  if (value === null || value === undefined) {
    return '—';
  }
  if (typeof value === 'string') {
    return value || '—';
  }
  if (!hasJsonContent(value)) {
    return '—';
  }
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return '—';
  }
};

const compactJson = (value: unknown): string => {
  if (!hasJsonContent(value)) {
    return '—';
  }
  if (typeof value === 'string') {
    return value;
  }
  try {
    return JSON.stringify(value);
  } catch {
    return '—';
  }
};

const itemColumns: TableProps<UsageRequestItemDetail>['columns'] = [
  {
    title: '计量项',
    dataIndex: 'item_code',
    key: 'item_code',
    fixed: 'left',
    width: 150,
    render: (value: string) => value || '—'
  },
  {
    title: '别名',
    dataIndex: 'alias_name',
    key: 'alias_name',
    width: 120,
    render: (value: string) => value || '—'
  },
  {
    title: '数量',
    dataIndex: 'quantity_micro',
    key: 'quantity_micro',
    width: 120,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '单位',
    dataIndex: 'unit',
    key: 'unit',
    width: 80,
    render: (value: string) => value || '—'
  },
  {
    title: '档位',
    dataIndex: 'level_key',
    key: 'level_key',
    width: 100,
    render: (value: string) => value || '—'
  },
  {
    title: '单价',
    dataIndex: 'unit_price_micro',
    key: 'unit_price_micro',
    width: 150,
    render: (value: number, record) =>
      `${formatMicroAmount(value)} / ${formatInteger(record.per_units)} ${record.unit}`
  },
  {
    title: '定价金额',
    dataIndex: 'amount_pricing_micro',
    key: 'amount_pricing_micro',
    width: 150,
    render: (value: number, record) =>
      record.pricing_currency
        ? `${record.pricing_currency} ${formatMicroAmount(value)}`
        : formatMicroAmount(value)
  },
  {
    title: '市场折算 CNY',
    dataIndex: 'amount_market_cny_micro',
    key: 'amount_market_cny_micro',
    width: 140,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '实扣 CNY',
    dataIndex: 'amount_cny_micro',
    key: 'amount_cny_micro',
    width: 130,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '换汇成本 CNY',
    dataIndex: 'fx_cost_cny_micro',
    key: 'fx_cost_cny_micro',
    width: 140,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '成本 CNY',
    dataIndex: 'cost_amount_cny_micro',
    key: 'cost_amount_cny_micro',
    width: 130,
    render: (value: number) => formatMicroAmount(value)
  },
  {
    title: '时间规则',
    dataIndex: 'time_rule_key',
    key: 'time_rule_key',
    width: 160,
    render: (value: string | null, record) =>
      `${value || '—'} · ${formatMultiplierBp(record.time_multiplier_bp)}`
  },
  {
    title: '售价折扣',
    dataIndex: 'group_multiplier_bp',
    key: 'group_multiplier_bp',
    width: 150,
    render: (value: number, record) =>
      formatSaleDiscount(value, record.sale_discount_source)
  },
  {
    title: '渠道折扣',
    dataIndex: 'channel_discount_bp',
    key: 'channel_discount_bp',
    width: 100,
    render: (value: number | undefined) =>
      formatMultiplierBp(value ?? 10000)
  },
  {
    title: '上游 Key',
    key: 'channel_key',
    width: 140,
    render: (_value, record) =>
      record.channel_key_label ||
      (record.channel_key_id ? record.channel_key_id.slice(0, 8) : '—')
  },
  {
    title: '汇率',
    key: 'fx_rate',
    width: 240,
    render: (_value, record) =>
      `${record.pricing_currency}→CNY 市场 ${formatRate(record.fx_market_rate)} / 生效 ${formatRate(record.fx_effective_rate)} / 加价 ${record.fx_markup_bp} bp${record.fx_source ? ` (${record.fx_source})` : ''}`
  },
  {
    title: '映射缺失',
    dataIndex: 'mapping_miss',
    key: 'mapping_miss',
    width: 100,
    render: (value: boolean) =>
      value ? <Tag color="orange">mapping_miss</Tag> : '否'
  },
  {
    title: '错误',
    key: 'error',
    width: 220,
    render: (_value, record) => {
      const hasError =
        hasJsonContent(record.upstream_error) ||
        Boolean(record.error_class) ||
        (record.http_status !== null &&
          (record.http_status < 200 || record.http_status >= 300));
      if (!hasError) {
        return '—';
      }
      const parts: string[] = [];
      if (record.error_class) {
        parts.push(record.error_class);
      }
      if (
        record.http_status !== null &&
        (record.http_status < 200 || record.http_status >= 300)
      ) {
        parts.push(`HTTP ${record.http_status}`);
      }
      const errorText = hasJsonContent(record.upstream_error)
        ? compactJson(record.upstream_error)
        : '';
      return `${parts.join(' · ')}${errorText ? ` · ${errorText}` : ''}` || '—';
    }
  }
];

const findUpstreamError = (detail: UsageRequestDetail): unknown => {
  for (const item of detail.items) {
    if (hasJsonContent(item.upstream_error)) {
      return item.upstream_error;
    }
  }
  return null;
};

const DetailBody = ({ detail }: { detail: UsageRequestDetail }) => {
  const statusMeta = STATUS_META[detail.status];
  const upstreamError = findUpstreamError(detail);
  const providerName =
    detail.items.find((item) => item.provider_name)?.provider_name ?? '';
  return (
    <div>
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label="请求 ID" span={2}>
          {detail.request_id}
        </Descriptions.Item>
        <Descriptions.Item label="租户">{detail.tenant_name}</Descriptions.Item>
        <Descriptions.Item label="模型">{detail.model}</Descriptions.Item>
        <Descriptions.Item label="Key">
          <KeyLabel item={detail} />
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
        <Descriptions.Item label="生效折扣">
          {formatSaleDiscount(
            detail.sale_discount_bp,
            detail.sale_discount_source
          )}
        </Descriptions.Item>
        <Descriptions.Item label="渠道成本折扣">
          {detail.channel_discount_bp === null ||
          detail.channel_discount_bp === undefined
            ? '—'
            : formatMultiplierBp(detail.channel_discount_bp)}
        </Descriptions.Item>
        <Descriptions.Item label="定价币种">
          {detail.pricing_currency || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="配置版本">
          {detail.config_revision ?? '—'}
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

      <h3 className="usage-drawer__section-title">链路与错误</h3>
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label="供应商">
          {providerName || detail.provider_code || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="供应商编码">
          {detail.provider_code || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="渠道">
          {detail.channel_name || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="上游模型">
          {detail.upstream_model || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="Trace ID">
          {detail.trace_id || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="上游请求 ID">
          {detail.upstream_request_id || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="入口协议">
          {detail.entry_protocol || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="上游协议">
          {detail.protocol || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="模型版本">
          {detail.model_version || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="版本 ID">
          {detail.version_id || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="错误分类">
          {detail.error_class || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="HTTP 状态">
          {detail.http_status ?? '—'}
        </Descriptions.Item>
        <Descriptions.Item label="上游错误" span={2}>
          <pre className="usage-json">{renderJson(upstreamError)}</pre>
        </Descriptions.Item>
      </Descriptions>

      <h3 className="usage-drawer__section-title">性能</h3>
      <Descriptions bordered size="small" column={2}>
        <Descriptions.Item label="首包">
          {detail.ttft_ms === null ? '—' : `${detail.ttft_ms} ms`}
        </Descriptions.Item>
        <Descriptions.Item label="上游首包">
          {detail.upstream_ttft_ms === null
            ? '—'
            : `${detail.upstream_ttft_ms} ms`}
        </Descriptions.Item>
        <Descriptions.Item label="总耗时">
          {detail.duration_ms} ms
        </Descriptions.Item>
        <Descriptions.Item label="上游耗时">
          {detail.items.find((item) => item.upstream_duration_ms > 0)
            ?.upstream_duration_ms ?? '—'}
          {detail.items.some((item) => item.upstream_duration_ms > 0)
            ? ' ms'
            : ''}
        </Descriptions.Item>
        <Descriptions.Item label="排队">
          {detail.queue_ms} ms
        </Descriptions.Item>
        <Descriptions.Item label="尝试次数">
          {detail.attempt_count}
        </Descriptions.Item>
        <Descriptions.Item label="流式">
          {detail.items.some((item) => item.stream) ? '是' : '否'}
        </Descriptions.Item>
        <Descriptions.Item label="输出 TPS">
          {formatRate(
            detail.items.find((item) => item.output_tps !== null)?.output_tps
          )}
        </Descriptions.Item>
        <Descriptions.Item label="网关节点">
          {detail.gateway_node || '—'}
        </Descriptions.Item>
        <Descriptions.Item label="启动时并发">
          {detail.inflight_at_start ?? '—'}
        </Descriptions.Item>
        <Descriptions.Item label="性能详情" span={2}>
          <pre className="usage-json">{renderJson(detail.perf)}</pre>
        </Descriptions.Item>
      </Descriptions>

      <h3 className="usage-drawer__section-title">扣费明细</h3>
      <Table<UsageRequestItemDetail>
        rowKey={(record) =>
          `${record.item_code}-${record.created_at}-${record.quantity_micro}-${record.amount_cny_micro}`
        }
        size="small"
        columns={itemColumns}
        dataSource={detail.items}
        pagination={false}
        scroll={{ x: 2600 }}
        locale={{ emptyText: '暂无扣费明细' }}
      />

      <h3 className="usage-drawer__section-title">上游尝试</h3>
      <Table<UsageAttemptItem>
        rowKey="attempt_index"
        size="small"
        columns={attemptColumns}
        dataSource={detail.attempts}
        pagination={false}
        scroll={{ x: 1560 }}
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
