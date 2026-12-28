import { useQuery } from '@tanstack/react-query';
import { Alert, DatePicker, Select, Table, type TableProps } from 'antd';
import type { Dayjs } from 'dayjs';
import { useState } from 'react';
import { listModelAliases } from '../../api/models';
import { listTenantsRequest } from '../../api/tenants';
import {
  getUsageReport,
  type UsageGroupBy,
  type UsageReportItem
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import { KeyLabel } from './KeyLabel';
import {
  formatMicroAmount,
  formatSaleDiscountRange,
  GROUP_BY_OPTIONS,
  PAGE_SIZE_OPTIONS,
  reportRowKey,
  toUtcEnd,
  toUtcStart
} from './format';

type ReportColumn = NonNullable<
  TableProps<UsageReportItem>['columns']
>[number];

const dimensionColumn = (groupBy: UsageGroupBy): ReportColumn => {
  switch (groupBy) {
    case 'tenant':
      return {
        title: '租户',
        key: 'tenant',
        render: (_value: unknown, record: UsageReportItem) => record.tenant_name || '—'
      };
    case 'model':
      return {
        title: '模型',
        key: 'model',
        render: (_value: unknown, record: UsageReportItem) => record.model || '—'
      };
    case 'channel':
      return {
        title: '渠道',
        key: 'channel',
        render: (_value: unknown, record: UsageReportItem) => record.channel_name || '—'
      };
    case 'key':
    default:
      return {
        title: 'Key',
        key: 'key',
        render: (_value: unknown, record: UsageReportItem) => (
          <KeyLabel item={record} />
        )
      };
  }
};

export function ReportTab() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [groupBy, setGroupBy] = useState<UsageGroupBy>('tenant');
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [model, setModel] = useState<string | undefined>(undefined);
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(null);

  const from = range ? toUtcStart(range[0]) : undefined;
  const to = range ? toUtcEnd(range[1]) : undefined;

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'usage-options'],
    queryFn: () => listTenantsRequest({ page: 1, pageSize: 100 })
  });

  const modelsQuery = useQuery({
    queryKey: ['models', 'usage-options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });

  const reportQuery = useQuery({
    queryKey: [
      'usage-report',
      page,
      pageSize,
      groupBy,
      tenantId,
      model,
      from,
      to
    ],
    queryFn: () =>
      getUsageReport({
        page,
        pageSize,
        groupBy,
        tenant_id: tenantId,
        model,
        from,
        to
      })
  });

  const tenantOptions =
    tenantsQuery.data?.items.map((tenant) => ({
      value: tenant.id,
      label: tenant.name
    })) ?? [];
  const modelNames = Array.from(
    new Set((modelsQuery.data?.items ?? []).map((item) => item.name))
  )
    .filter((name) => name.length > 0)
    .sort((left, right) => left.localeCompare(right));
  const modelOptions = modelNames.map((name) => ({
    value: name,
    label: name
  }));

  const columns: TableProps<UsageReportItem>['columns'] = [
    dimensionColumn(groupBy),
    {
      title: '请求数',
      dataIndex: 'requests',
      key: 'requests',
      align: 'right'
    },
    {
      title: '提示 Token',
      dataIndex: 'prompt_tokens',
      key: 'prompt_tokens',
      align: 'right'
    },
    {
      title: '补全 Token',
      dataIndex: 'completion_tokens',
      key: 'completion_tokens',
      align: 'right'
    },
    {
      title: '总 Token',
      dataIndex: 'total_tokens',
      key: 'total_tokens',
      align: 'right'
    },
    {
      title: '生效折扣',
      key: 'effective_discount',
      width: 170,
      render: (_, record) =>
        formatSaleDiscountRange(
          record.sale_discount_bp_min,
          record.sale_discount_bp_max,
          record.sale_discount_source
        )
    },
    {
      title: '成本',
      dataIndex: 'cost_micro',
      key: 'cost_micro',
      align: 'right',
      render: (value: number) => formatMicroAmount(value)
    },
    {
      title: '上游成本',
      dataIndex: 'upstream_cost_micro',
      key: 'upstream_cost_micro',
      align: 'right',
      render: (value: number) => formatMicroAmount(value)
    },
    {
      title: '毛利',
      dataIndex: 'profit_micro',
      key: 'profit_micro',
      align: 'right',
      render: (value: number) => formatMicroAmount(value)
    }
  ];

  const reportError = reportQuery.isError
    ? describeApiError(reportQuery.error, '加载账单报表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar usage-toolbar">
        <Select
          value={groupBy}
          aria-label="账单维度"
          options={GROUP_BY_OPTIONS.map((item) => ({
            value: item.value,
            label: item.label
          }))}
          onChange={(value) => {
            setGroupBy(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={tenantId}
          placeholder="租户"
          aria-label="筛选报表租户"
          options={tenantOptions}
          loading={tenantsQuery.isFetching}
          onChange={(value) => {
            setTenantId(value);
            setPage(1);
          }}
        />
        <label htmlFor="admin-report-model" className="sr-only">
          筛选报表模型
        </label>
        <Select
          id="admin-report-model"
          allowClear
          showSearch
          optionFilterProp="label"
          value={model}
          placeholder="全部模型"
          options={modelOptions}
          loading={modelsQuery.isLoading}
          style={{ minWidth: 180 }}
          onChange={(value) => {
            setModel(value);
            setPage(1);
          }}
        />
        <DatePicker.RangePicker
          value={range}
          onChange={(dates) => {
            if (dates && dates[0] && dates[1]) {
              setRange([dates[0], dates[1]]);
            } else {
              setRange(null);
            }
            setPage(1);
          }}
        />
      </div>
      {reportError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={reportError.message}
          description={reportError.description}
        />
      )}
      <Table<UsageReportItem>
        rowKey={(record) => reportRowKey(record, groupBy)}
        columns={columns}
        dataSource={reportQuery.data?.items ?? []}
        loading={reportQuery.isFetching}
        locale={{ emptyText: '暂无账单数据' }}
        scroll={{ x: 1260 }}
        pagination={{
          current: page,
          pageSize,
          total: reportQuery.data?.total ?? 0,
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
    </div>
  );
}
