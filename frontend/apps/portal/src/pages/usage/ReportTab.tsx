import { DownloadOutlined, ReloadOutlined } from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  DatePicker,
  Select,
  Table,
  type TableProps
} from 'antd';
import type { Dayjs } from 'dayjs';
import { useState } from 'react';
import {
  exportUsageReport,
  getUsageReport,
  listUsageModels,
  type UsageGroupBy,
  type UsageReportItem
} from '../../api/usage';
import { formatMoney } from '@model-ferry/shared-utils';
import { describeApiError, showApiError } from '../../app/feedback';
import { KeyLabel } from './KeyLabel';
import {
  formatInteger,
  GROUP_BY_OPTIONS,
  initialUsageRange,
  PAGE_SIZE_OPTIONS,
  reportRowKey,
  shanghaiDatePresets,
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
    render: (_value: unknown, record: UsageReportItem) => (
      <KeyLabel item={record} />
    )
  };
};

export function ReportTab() {
  const { notification } = App.useApp();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [groupBy, setGroupBy] = useState<UsageGroupBy>('key');
  const [model, setModel] = useState<string | undefined>(undefined);
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(() =>
    initialUsageRange()
  );
  const [refreshKey, setRefreshKey] = useState(0);
  const [exporting, setExporting] = useState(false);

  const from = range ? toShanghaiStart(range[0]) : undefined;
  const to = range ? toShanghaiEnd(range[1]) : undefined;

  const modelsQuery = useQuery({
    queryKey: ['portal-usage-models'],
    queryFn: () => listUsageModels()
  });
  const modelNames = Array.from(
    new Set(
      (modelsQuery.data?.items ?? []).filter(
        (name): name is string => typeof name === 'string' && name.length > 0
      )
    )
  );
  if (model && !modelNames.includes(model)) {
    modelNames.push(model);
  }
  const modelOptions = modelNames
    .sort((left, right) => left.localeCompare(right))
    .map((name) => ({ value: name, label: name }));

  const reportQuery = useQuery({
    queryKey: [
      'usage-report',
      page,
      pageSize,
      groupBy,
      model,
      from,
      to,
      refreshKey
    ],
    queryFn: () =>
      getUsageReport({
        page,
        pageSize,
        groupBy,
        model,
        from,
        to
      })
  });

  const resetFilters = () => {
    setGroupBy('key');
    setModel(undefined);
    setRange(initialUsageRange());
    setPage(1);
    setRefreshKey((value) => value + 1);
  };

  const columns: TableProps<UsageReportItem>['columns'] = [
    dimensionColumn(groupBy),
    {
      title: '请求数',
      dataIndex: 'requests',
      key: 'requests',
      align: 'right',
      render: (value: number) => formatInteger(value)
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
      title: '总 Tokens',
      dataIndex: 'total_tokens',
      key: 'total_tokens',
      align: 'right',
      render: (value: number) => formatInteger(value)
    },
    {
      title: '消费金额（元）',
      dataIndex: 'cost_micro',
      key: 'cost_micro',
      align: 'right',
      render: (value: number) => formatMoney(value, 'CNY')
    }
  ];

  const reportError = reportQuery.isError
    ? describeApiError(reportQuery.error, '加载账单数据失败')
    : null;

  const handleExport = async () => {
    setExporting(true);
    try {
      const result = await exportUsageReport({
        from,
        to,
        model,
        groupBy
      });
      const url = URL.createObjectURL(result.blob);
      try {
        const link = document.createElement('a');
        link.href = url;
        link.download =
          result.fileName || `usage-report-${groupBy}-${Date.now()}.csv`;
        document.body.appendChild(link);
        link.click();
        link.remove();
      } finally {
        URL.revokeObjectURL(url);
      }
      notification.success({ message: '账单 CSV 已开始下载' });
    } catch (error) {
      showApiError(notification, error, '导出账单 CSV 失败');
    } finally {
      setExporting(false);
    }
  };

  return (
    <div>
      <div
        className="usage-filter-panel usage-filter-panel--compact"
        aria-label="账单筛选"
      >
        <div className="usage-filter-grid">
          <div className="usage-filter-field usage-filter-field--compact">
            <span className="usage-filter-label">统计维度</span>
            <Select
              value={groupBy}
              aria-label="账单维度"
              options={GROUP_BY_OPTIONS.map((item) => ({
                value: item.value,
                label: item.label
              }))}
              style={{ width: '100%' }}
              onChange={(value) => {
                setGroupBy(value);
                setPage(1);
              }}
            />
          </div>
          <div className="usage-filter-field usage-filter-field--compact">
            <label
              className="usage-filter-label"
              htmlFor="portal-bill-model"
            >
              模型
            </label>
            <Select
              id="portal-bill-model"
              allowClear
              showSearch
              optionFilterProp="label"
              value={model}
              placeholder="全部模型"
              options={modelOptions}
              loading={modelsQuery.isLoading}
              style={{ width: '100%' }}
              onChange={(value) => {
                setModel(value);
                setPage(1);
              }}
            />
          </div>
          <div className="usage-filter-field usage-filter-field--date">
            <span className="usage-filter-label">时间范围</span>
            <DatePicker.RangePicker
              value={range}
              presets={shanghaiDatePresets()}
              style={{ width: '100%' }}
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
          <div className="usage-filter-field usage-filter-field--summary">
            <span className="usage-filter-label">账单概览</span>
            <span className="usage-filter-summary">
              {reportQuery.isFetching
                ? '正在刷新数据...'
                : `共 ${reportQuery.data?.total ?? 0} 条汇总`}
            </span>
          </div>
          <div className="usage-filter-actions usage-filter-actions--report">
            <Button
              icon={<DownloadOutlined aria-hidden="true" />}
              loading={exporting}
              onClick={() => void handleExport()}
            >
              导出 CSV
            </Button>
            <Button onClick={resetFilters}>重置</Button>
            <Button
              icon={<ReloadOutlined aria-hidden="true" />}
              loading={reportQuery.isFetching}
              onClick={() => {
                setPage(1);
                setRefreshKey((value) => value + 1);
              }}
            >
              刷新
            </Button>
          </div>
        </div>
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
