import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Input,
  Popconfirm,
  Select,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  createModelAlias,
  deleteModelAlias,
  listModelAliases,
  updateModelAlias,
  type ModelAliasStatus,
  type ModelAliasSummary
} from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';
import {
  ModelAliasFormModal,
  type ModelAliasFormValues
} from './ModelAliasFormModal';
import { PriceConfigDrawer } from './PriceConfigDrawer';
import { VersionManagerDrawer } from './VersionManagerDrawer';
import {
  MODALITY_LABELS,
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS,
  formatTokenCount,
  normalizeReasoningEfforts
} from './constants';

const LISTING_TOOLTIP = '配置路由目标后自动上架，租户可见';

function CapabilitySummary({ record }: { record: ModelAliasSummary }) {
  const inputModalities = record.input_modalities ?? ['text'];
  const outputModalities = record.output_modalities ?? ['text'];
  const hasContext =
    record.max_context_tokens !== null &&
    record.max_context_tokens !== undefined;
  const hasOutput =
    record.max_output_tokens !== null &&
    record.max_output_tokens !== undefined;
  const thinkingEnabled = record.thinking_enabled ?? true;
  const reasoningEfforts = normalizeReasoningEfforts(record.reasoning_efforts);
  return (
    <Space direction="vertical" size={2}>
      <Space size={[4, 4]} wrap>
        {inputModalities.map((modality) => (
          <Tag key={`in-${modality}`} color="blue">
            {MODALITY_LABELS[modality] ?? modality}
          </Tag>
        ))}
        <span aria-hidden="true">→</span>
        {outputModalities.map((modality) => (
          <Tag key={`out-${modality}`} color="cyan">
            {MODALITY_LABELS[modality] ?? modality}
          </Tag>
        ))}
      </Space>
      <Space size={[4, 4]} wrap>
        {record.supports_tools && <Tag color="purple">工具</Tag>}
        {record.supports_structured_output && (
          <Tag color="gold">结构化输出</Tag>
        )}
        <Tag color={thinkingEnabled ? 'blue' : 'default'}>
          {thinkingEnabled
            ? `思考:开${reasoningEfforts.length > 0 ? `·${reasoningEfforts.join('/')}` : ''}`
            : '思考:关'}
        </Tag>
        {!record.supports_tools && !record.supports_structured_output && (
          <Typography.Text type="secondary">无扩展能力</Typography.Text>
        )}
      </Space>
      <Typography.Text type="secondary">
        {hasContext || hasOutput
          ? `上下文 ${formatTokenCount(record.max_context_tokens)} · 输出 ${formatTokenCount(record.max_output_tokens)}`
          : '上下文/输出未限制'}
      </Typography.Text>
    </Space>
  );
}

export function ModelAliasesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ModelAliasStatus | undefined>(undefined);
  const navigate = useNavigate();
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ModelAliasSummary | null>(null);
  const [pricingAlias, setPricingAlias] = useState<ModelAliasSummary | null>(
    null
  );
  const [versionAlias, setVersionAlias] = useState<ModelAliasSummary | null>(
    null
  );

  const listQuery = useQuery({
    queryKey: ['model-aliases', page, pageSize, keyword, status],
    queryFn: () => listModelAliases({ page, pageSize, keyword, status })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ModelAliasSummary | null;
      values: ModelAliasFormValues;
    }) => {
      const input = {
        provider_id: values.provider_id,
        description: (values.description ?? '').trim(),
        status: values.status,
        input_modalities: values.input_modalities,
        output_modalities: values.output_modalities,
        supports_structured_output: values.supports_structured_output,
        supports_tools: values.supports_tools,
        max_context_tokens: values.max_context_tokens,
        max_output_tokens: values.max_output_tokens,
        thinking_enabled: values.thinking_enabled,
        reasoning_efforts: values.reasoning_efforts
      };
      return record
        ? updateModelAlias(record.id, input)
        : createModelAlias({
            name: values.name.trim().toLowerCase(),
            ...input
          });
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteModelAlias(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
  };

  const handleSubmit = async (values: ModelAliasFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '模型别名已更新' : '模型别名已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新模型别名失败' : '创建模型别名失败'
      );
    }
  };

  const handleDelete = async (record: ModelAliasSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '模型别名已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除模型别名失败');
    }
  };

  const columns: TableProps<ModelAliasSummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      render: (value: string, record) => value || record.owned_by || '—'
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ModelAliasStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    {
      title: '上架状态',
      dataIndex: 'is_listed',
      key: 'is_listed',
      render: (value: boolean | undefined) => (
        <Tooltip title={LISTING_TOOLTIP}>
          {value ? (
            <Tag color="green">已上架</Tag>
          ) : (
            <Tag>未上架</Tag>
          )}
        </Tooltip>
      )
    },
    {
      title: '能力摘要',
      key: 'capabilities',
      render: (_, record) => <CapabilitySummary record={record} />
    },
    {
      title: '当前版本',
      key: 'version',
      render: (_, record) =>
        record.active_version
          ? `${record.active_version}（${record.version_count ?? 0} 个版本）`
          : `未设置（${record.version_count ?? 0} 个版本）`
    },
    { title: '路由目标数', dataIndex: 'target_count', key: 'target_count' },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) => dayjs(value).format('YYYY-MM-DD HH:mm:ss')
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => setVersionAlias(record)}
          >
            版本管理
          </Button>
          <Button
            type="link"
            size="small"
            onClick={() => setPricingAlias(record)}
          >
            价格配置
          </Button>
          <Button
            type="link"
            size="small"
            onClick={() =>
              navigate(`/route-targets?alias_id=${encodeURIComponent(record.id)}`)
            }
          >
            路由目标
          </Button>
          <Button
            type="link"
            size="small"
            onClick={() => {
              setEditing(record);
              setFormOpen(true);
            }}
          >
            编辑
          </Button>
          <Popconfirm
            title="确认删除该模型别名？"
            description="存在路由目标或价格时无法删除"
            okText="删除"
            cancelText="取消"
            okButtonProps={{ danger: true }}
            onConfirm={() => handleDelete(record)}
          >
            <Button type="link" size="small" danger>
              删除
            </Button>
          </Popconfirm>
        </Space>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载模型别名列表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索模型别名或供应商"
          aria-label="搜索模型别名"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选模型别名状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
        <Button
          type="primary"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建模型别名
        </Button>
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
      <Table<ModelAliasSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无模型别名' }}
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
      <ModelAliasFormModal
        open={formOpen}
        record={editing}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      <PriceConfigDrawer
        alias={pricingAlias}
        onClose={() => setPricingAlias(null)}
      />
      <VersionManagerDrawer
        alias={versionAlias}
        onClose={() => setVersionAlias(null)}
      />
    </div>
  );
}
