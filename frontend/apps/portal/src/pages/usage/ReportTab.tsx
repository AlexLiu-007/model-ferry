import { useQuery } from '@tanstack/react-query';
import { Alert, DatePicker, Select, Table, type TableProps } from 'antd';
import type { Dayjs } from 'dayjs';
import { useState } from 'react';
import {
  getUsageReport,
  type UsageGroupBy,
  type UsageReportItem
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import {
  formatMicroAmount,
  GROUP_BY_OPTIONS,
  PAGE_SIZE_OPTIONS,
  reportRowKey,
  shanghaiTodayRange,
  toShanghaiEnd,
  toShanghaiStart
} from './format';

type ReportColumn = NonNullable<
  TableProps<UsageReportItem>['columns']
>[number];

const dimensionColumn = (groupBy: UsageGroupBy): ReportColumn => {
  if (groupBy === 'model') {
    return {
      title: '模型',
      key: 'model',
      render: (_value: unknown, record: UsageReportItem) => record.model || '—'
    };
  }
  return {
    title: 'Key',
    key: 'key',
    render: (_value: unknown, record: UsageReportItem) => {
      if (record.key_name) {
        return record.key_prefix
          ? `${record.key_prefix} · ${record.key_name}`
          : record.key_name;
      }
      return record.key_prefix || '—';
    }
  };
};

export function ReportTab() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [groupBy, setGroupBy] = useState<UsageGroupBy>('key');
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(() => {
    const today = shanghaiTodayRange();
    return [today.dayjsStart, today.dayjsEnd];
  });

  const from = range ? toShanghaiStart(range[0]) : undefined;
  const to = range ? toShanghaiEnd(range[1]) : undefined;

  const reportQuery = useQuery({
    queryKey: ['usage-report', page, pageSize, groupBy, from, to],
    queryFn: () =>
      getUsageReport({
        page,
        pageSize,
        groupBy,
        from,
        to
      })
  });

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
      title: '消费金额',
      dataIndex: 'cost_micro',
      key: 'cost_micro',
      align: 'right',
      render: (value: number) => formatMicroAmount(value)
    }
  ];

  const reportError = reportQuery.isError
    ? describeApiError(reportQuery.error, '加载账单数据失败')
    : null;

  return (
    <div>
      <div className="usage-toolbar">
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
          className="portal-error"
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
        scroll={{ x: 900 }}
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
