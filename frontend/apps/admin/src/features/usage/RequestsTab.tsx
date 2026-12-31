import { SearchOutlined } from '@ant-design/icons';
import { keepPreviousData, useQuery } from '@tanstack/react-query';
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
import { fetchAllModelAliases, fetchAllTenants } from '../../api/options';
import {
  getUsageModels,
  listUsageRequests,
  type UsageRequestItem,
  type UsageStatus
} from '../../api/usage';
import { describeApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import { formatMoney } from '../../utils/money';
import {
  defaultUsageDateRange,
  formatDateTime,
  PAGE_SIZE_OPTIONS,
  STATUS_META,
  STATUS_OPTIONS,
  toUtcEnd,
  toUtcStart
} from './format';
import { KeyLabel } from './KeyLabel';
import { RequestDetailDrawer } from './RequestDetailDrawer';

export function RequestsTab() {
  const { can } = usePermissions();
  const canFinancial = can('usage:financial');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [draftKeyword, setDraftKeyword] = useState('');
  const [draftModel, setDraftModel] = useState('');
  const [draftStatus, setDraftStatus] = useState<UsageStatus | undefined>(
    undefined
  );
  const [draftTenantId, setDraftTenantId] = useState<string | undefined>(
    undefined
  );
  const [draftRange, setDraftRange] = useState<[Dayjs, Dayjs] | null>(() =>
    defaultUsageDateRange()
  );
  const [keyword, setKeyword] = useState('');
  const [model, setModel] = useState('');
  const [status, setStatus] = useState<UsageStatus | undefined>(undefined);
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(() =>
    defaultUsageDateRange()
  );
  const [searchVersion, setSearchVersion] = useState(0);
  const [selectedRequestId, setSelectedRequestId] = useState<string | null>(
    null
  );

  const from = range ? toUtcStart(range[0]) : undefined;
  const to = range ? toUtcEnd(range[1]) : undefined;

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'usage-options'],
    queryFn: fetchAllTenants
  });

  const modelsQuery = useQuery({
    queryKey: ['models', 'usage-options'],
    queryFn: async () => {
      try {
        const response = await getUsageModels();
        return {
          items: response.items.map((name) => ({ name })),
          total: response.items.length,
          truncated: false
        };
      } catch {
        return fetchAllModelAliases();
      }
    }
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
        tenant_id: tenantId,
        from,
        to
      }),
    placeholderData: keepPreviousData
  });

  const tenantOptions =
    tenantsQuery.data?.items.map((tenant) => ({
      value: tenant.id,
      label: tenant.name
    })) ?? [];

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
    setTenantId(draftTenantId);
    setRange(draftRange);
    setPage(1);
    setSearchVersion((value) => value + 1);
  };

  const resetFilters = () => {
    setDraftKeyword('');
    setDraftModel('');
    setDraftStatus(undefined);
    setDraftTenantId(undefined);
    setDraftRange(defaultUsageDateRange());
    setKeyword('');
    setModel('');
    setStatus(undefined);
    setTenantId(undefined);
    setRange(defaultUsageDateRange());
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
    ...(canFinancial
      ? [
          {
            title: '成本（元）',
            dataIndex: 'cost_micro',
            key: 'cost_micro',
            align: 'right' as const,
            render: (value: number, record: UsageRequestItem) => (
              <span title={record.currency}>
                {formatMoney(value, record.currency || 'CNY')}
              </span>
            )
          }
        ]
      : []),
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
        className="admin-usage-filter"
        onSubmit={(event) => {
          event.preventDefault();
          applyFilters();
        }}
      >
        <div className="admin-usage-filter__grid">
          <div className="admin-usage-filter__field admin-usage-filter__field--keyword">
            <label
              className="admin-usage-filter__label"
              htmlFor="admin-usage-keyword"
            >
              关键词
            </label>
            <Input
              id="admin-usage-keyword"
              allowClear
              value={draftKeyword}
              prefix={<SearchOutlined aria-hidden="true" />}
              onChange={(event) => setDraftKeyword(event.target.value)}
              placeholder="请求 ID / Key 名称 / Key 前缀"
              aria-label="搜索用量日志"
            />
          </div>
          <div className="admin-usage-filter__field">
            <label
              className="admin-usage-filter__label"
              htmlFor="admin-usage-model"
            >
              模型
            </label>
            <Select
              id="admin-usage-model"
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
          <div className="admin-usage-filter__field">
            <label
              className="admin-usage-filter__label"
              htmlFor="admin-usage-status"
            >
              状态
            </label>
            <Select
              id="admin-usage-status"
              allowClear
              value={draftStatus}
              placeholder="全部状态"
              options={STATUS_OPTIONS}
              style={{ width: '100%' }}
              onChange={(value) => setDraftStatus(value)}
            />
          </div>
          <div className="admin-usage-filter__field">
            <label
              className="admin-usage-filter__label"
              htmlFor="admin-usage-tenant"
            >
              租户
            </label>
            <Select
              id="admin-usage-tenant"
              allowClear
              showSearch
              optionFilterProp="label"
              value={draftTenantId}
              placeholder="全部租户"
              options={tenantOptions}
              loading={tenantsQuery.isFetching}
              style={{ width: '100%' }}
              onChange={(value) => setDraftTenantId(value)}
            />
          </div>
          <div className="admin-usage-filter__field">
            <span className="admin-usage-filter__label">时间范围</span>
            <DatePicker.RangePicker
              value={draftRange}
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
        <div className="admin-usage-filter__footer">
          <span className="admin-usage-filter__summary">
            {listQuery.isFetching
              ? '正在刷新数据...'
              : `共 ${listQuery.data?.total ?? 0} 条记录`}
          </span>
          <div className="admin-usage-filter__actions">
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
      <OptionsTruncatedHint
        truncated={
          (tenantsQuery.data?.truncated ?? false) ||
          (modelsQuery.data?.truncated ?? false)
        }
      />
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
