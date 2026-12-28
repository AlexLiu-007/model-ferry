import { SearchOutlined } from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  DatePicker,
  Input,
  Select,
  Table,
  Tag,
  type TableProps
} from 'antd';
import type { Dayjs } from 'dayjs';
import { useState } from 'react';
import { listPortalModels } from '../../api/models';
import {
  listUsageRequests,
  type UsageRequestItem,
  type UsageStatus
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import {
  formatDateTime,
  formatInteger,
  formatSaleDiscount,
  initialUsageRange,
  PAGE_SIZE_OPTIONS,
  shanghaiDatePresets,
  STATUS_META,
  STATUS_OPTIONS,
  totalCacheTokens,
  toShanghaiEnd,
  toShanghaiStart
} from './format';
import { KeyLabel } from './KeyLabel';
import { RequestDetailDrawer } from './RequestDetailDrawer';

export function RequestsTab() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [initialRange] = useState(() => initialUsageRange());
  const [draftKeyword, setDraftKeyword] = useState('');
  const [draftModel, setDraftModel] = useState('');
  const [draftStatus, setDraftStatus] = useState<UsageStatus | undefined>(
    undefined
  );
  const [draftRange, setDraftRange] = useState<[Dayjs, Dayjs] | null>(
    initialRange
  );
  const [keyword, setKeyword] = useState('');
  const [model, setModel] = useState('');
  const [status, setStatus] = useState<UsageStatus | undefined>(undefined);
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(initialRange);
  const [searchVersion, setSearchVersion] = useState(0);
  const [selectedRequestId, setSelectedRequestId] = useState<string | null>(
    null
  );

  const from = range ? toShanghaiStart(range[0]) : undefined;
  const to = range ? toShanghaiEnd(range[1]) : undefined;

  const listQuery = useQuery({
    queryKey: [
      'usage-requests',
      page,
      pageSize,
      keyword,
      model,
      status,
      from,
      to,
      searchVersion
    ],
    queryFn: () =>
      listUsageRequests({
        page,
        pageSize,
        keyword: keyword || undefined,
        model: model || undefined,
        status,
        from,
        to
      })
  });

  const modelsQuery = useQuery({
    queryKey: ['portal-models'],
    queryFn: () => listPortalModels()
  });
  const modelNames = Array.from(
    new Set([
      ...(modelsQuery.data?.items ?? []).map((item) => item.name),
      ...(listQuery.data?.items ?? []).map((item) => item.model)
    ])
  ).filter((name) => name.length > 0);
  if (draftModel && !modelNames.includes(draftModel)) {
    modelNames.push(draftModel);
  }
  modelNames.sort((left, right) => left.localeCompare(right));
  const modelOptions = modelNames.map((name) => ({
    value: name,
    label: name
  }));

  const applyFilters = () => {
    setKeyword(draftKeyword.trim());
    setModel(draftModel.trim());
    setStatus(draftStatus);
    setRange(draftRange);
    setPage(1);
    setSearchVersion((value) => value + 1);
  };

  const resetFilters = () => {
    const nextRange = initialUsageRange();
    setDraftKeyword('');
    setDraftModel('');
    setDraftStatus(undefined);
    setDraftRange(nextRange);
    setKeyword('');
    setModel('');
    setStatus(undefined);
    setRange(nextRange);
    setPage(1);
    setSearchVersion((value) => value + 1);
  };

  const columns: TableProps<UsageRequestItem>['columns'] = [
    {
      title: '请求 ID',
      dataIndex: 'request_id',
      key: 'request_id',
      ellipsis: true,
      width: 220
    },
    {
      title: 'Key',
      key: 'key',
      ellipsis: true,
      render: (_, record) => <KeyLabel item={record} />
    },
    { title: '模型', dataIndex: 'model', key: 'model', ellipsis: true },
    {
      title: '生效折扣',
      key: 'effective_discount',
      width: 140,
      render: (_, record) =>
        formatSaleDiscount(record.sale_discount_bp, record.sale_discount_source)
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: UsageStatus) => {
        const meta = STATUS_META[value];
        return <Tag color={meta.color}>{meta.label}</Tag>;
      }
    },
    {
      title: '输入 Tokens',
      dataIndex: 'prompt_tokens',
      key: 'prompt_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '输出 Tokens',
      dataIndex: 'completion_tokens',
      key: 'completion_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '缓存 Tokens',
      key: 'cache_tokens',
      align: 'right',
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
      render: (value: number) => formatInteger(value)
    },
    {
      title: '耗时',
      dataIndex: 'duration_ms',
      key: 'duration_ms',
      align: 'right',
      render: (value: number) => `${value} ms`
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Button
          type="link"
          size="small"
          onClick={(event) => {
            event.stopPropagation();
            setSelectedRequestId(record.request_id);
          }}
        >
          详情
        </Button>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载用量日志失败')
    : null;

  return (
    <div>
      <form
        className="usage-filter-panel"
        aria-label="用量日志筛选"
        onSubmit={(event) => {
          event.preventDefault();
          applyFilters();
        }}
      >
        <div className="usage-filter-grid">
          <div className="usage-filter-field usage-filter-field--keyword">
            <span className="usage-filter-label">关键词</span>
            <Input
              allowClear
              value={draftKeyword}
              prefix={<SearchOutlined aria-hidden="true" />}
              onChange={(event) => setDraftKeyword(event.target.value)}
              placeholder="请求 ID / Key 名称 / Key 前缀"
              aria-label="搜索用量日志"
            />
          </div>
          <div className="usage-filter-field">
            <label
              className="usage-filter-label"
              htmlFor="usage-request-model-filter"
            >
              模型
            </label>
            <Select
              id="usage-request-model-filter"
              allowClear
              showSearch
              optionFilterProp="label"
              value={draftModel || undefined}
              onChange={(value) => setDraftModel(value ?? '')}
              placeholder="全部模型"
              loading={modelsQuery.isLoading}
              options={modelOptions}
              style={{ width: '100%' }}
            />
          </div>
          <div className="usage-filter-field">
            <span className="usage-filter-label">状态</span>
            <Select
              allowClear
              value={draftStatus}
              placeholder="全部状态"
              aria-label="筛选请求状态"
              options={STATUS_OPTIONS}
              style={{ width: '100%' }}
              onChange={(value) => setDraftStatus(value)}
            />
          </div>
          <div className="usage-filter-field usage-filter-field--date">
            <span className="usage-filter-label">时间范围</span>
            <DatePicker.RangePicker
              value={draftRange}
              presets={shanghaiDatePresets()}
              style={{ width: '100%' }}
              onChange={(dates) => {
                if (dates && dates[0] && dates[1]) {
                  setDraftRange([dates[0], dates[1]]);
                } else {
                  setDraftRange(null);
                }
              }}
            />
          </div>
        </div>
        <div className="usage-filter-footer">
          <span className="usage-filter-summary">
            {listQuery.isFetching
              ? '正在刷新数据...'
              : `共 ${listQuery.data?.total ?? 0} 条记录`}
          </span>
          <div className="usage-filter-actions">
            <Button onClick={resetFilters}>重置</Button>
            <Button
              type="primary"
              htmlType="submit"
              icon={<SearchOutlined aria-hidden="true" />}
              loading={listQuery.isFetching}
            >
              搜索
            </Button>
          </div>
        </div>
      </form>
      {listError && (
        <Alert
          className="portal-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<UsageRequestItem>
        rowKey="request_id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无用量记录' }}
        scroll={{ x: 1500 }}
        onRow={(record) => ({
          onClick: () => setSelectedRequestId(record.request_id)
        })}
        pagination={{
          current: page,
          pageSize,
          total: listQuery.data?.total ?? 0,
          showSizeChanger: true,
          pageSizeOptions: PAGE_SIZE_OPTIONS,
          showTotal: (total) => `共 ${total} 条`,
          onChange: (nextPage, nextPageSize) => {
            if (nextPageSize !== pageSize) {
              setPageSize(nextPageSize);
              setPage(1);
            } else {
              setPage(nextPage);
            }
          }
        }}
      />
      <RequestDetailDrawer
        requestId={selectedRequestId}
        onClose={() => setSelectedRequestId(null)}
      />
    </div>
  );
}
