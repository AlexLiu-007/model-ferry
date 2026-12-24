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
import { listTenantsRequest } from '../../api/tenants';
import {
  listUsageRequests,
  type UsageRequestItem,
  type UsageStatus
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import {
  formatDateTime,
  formatMicroAmount,
  PAGE_SIZE_OPTIONS,
  requestKeyLabel,
  STATUS_META,
  STATUS_OPTIONS,
  toUtcEnd,
  toUtcStart
} from './format';
import { RequestDetailDrawer } from './RequestDetailDrawer';

interface RangeState {
  range: [Dayjs, Dayjs] | null;
}

export function RequestsTab() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [modelText, setModelText] = useState('');
  const [model, setModel] = useState('');
  const [status, setStatus] = useState<UsageStatus | undefined>(undefined);
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [rangeState, setRangeState] = useState<RangeState>({ range: null });
  const [selectedRequestId, setSelectedRequestId] = useState<string | null>(
    null
  );

  const from = rangeState.range ? toUtcStart(rangeState.range[0]) : undefined;
  const to = rangeState.range ? toUtcEnd(rangeState.range[1]) : undefined;

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'usage-options'],
    queryFn: () => listTenantsRequest({ page: 1, pageSize: 100 })
  });

  const listQuery = useQuery({
    queryKey: [
      'usage-requests',
      page,
      pageSize,
      keyword,
      model,
      status,
      tenantId,
      from,
      to
    ],
    queryFn: () =>
      listUsageRequests({
        page,
        pageSize,
        keyword: keyword || undefined,
        model: model || undefined,
        status,
        tenant_id: tenantId,
        from,
        to
      })
  });

  const tenantOptions =
    tenantsQuery.data?.items.map((tenant) => ({
      value: tenant.id,
      label: tenant.name
    })) ?? [];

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
      render: (_, record) => requestKeyLabel(record)
    },
    {
      title: '租户',
      dataIndex: 'tenant_name',
      key: 'tenant_name',
      ellipsis: true
    },
    { title: '模型', dataIndex: 'model', key: 'model', ellipsis: true },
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
      title: '总 Token',
      dataIndex: 'total_tokens',
      key: 'total_tokens',
      align: 'right'
    },
    {
      title: '成本',
      dataIndex: 'cost_micro',
      key: 'cost_micro',
      align: 'right',
      render: (value: number, record) => (
        <span title={record.currency}>{formatMicroAmount(value)}</span>
      )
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
      <div className="admin-users-toolbar usage-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索请求 ID / Key 前缀 / Key 名称"
          aria-label="搜索用量日志"
          enterButton="搜索"
        />
        <Input
          allowClear
          value={modelText}
          onChange={(event) => setModelText(event.target.value)}
          onPressEnter={() => {
            setModel(modelText.trim());
            setPage(1);
          }}
          placeholder="模型（精确）"
          aria-label="筛选模型"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选请求状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={tenantId}
          placeholder="租户"
          aria-label="筛选租户"
          options={tenantOptions}
          loading={tenantsQuery.isFetching}
          onChange={(value) => {
            setTenantId(value);
            setPage(1);
          }}
        />
        <DatePicker.RangePicker
          value={rangeState.range}
          onChange={(dates) => {
            if (dates && dates[0] && dates[1]) {
              setRangeState({ range: [dates[0], dates[1]] });
            } else {
              setRangeState({ range: null });
            }
            setPage(1);
          }}
        />
      </div>
      {listError && (
        <Alert
          className="admin-users-error"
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
        scroll={{ x: 1280 }}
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
