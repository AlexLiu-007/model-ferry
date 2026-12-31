import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient
} from '@tanstack/react-query';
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
  type TableProps
} from 'antd';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  createModelAlias,
  deleteModelAlias,
  listModelAliases,
  updateModelAlias,
  type ModelAliasStatus,
  type ModelAliasSummary
} from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import {
  ModelAliasFormModal,
  type ModelAliasFormValues
} from './ModelAliasFormModal';
import { PriceConfigDrawer } from './PriceConfigDrawer';
import { VersionManagerDrawer } from './VersionManagerDrawer';
import {
  DEFAULT_ENTRY_PROTOCOLS,
  ENTRY_PROTOCOL_LABELS,
  MODALITY_LABELS,
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS,
  formatTokenCount,
  normalizeEntryProtocols,
  normalizeReasoningEfforts
} from './constants';

const LISTING_TOOLTIP = '配置模型路由后自动上架，租户可见';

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
  const entryProtocols = normalizeEntryProtocols(
    record.entry_protocols ?? DEFAULT_ENTRY_PROTOCOLS
  );
  return (
    <div className="model-capability">
      <div className="model-capability__row">
        <span className="model-capability__io">
          {inputModalities.map((modality) => (
            <Tag
              key={`in-${modality}`}
              className="model-capability__tag model-capability__tag--io"
            >
              {MODALITY_LABELS[modality] ?? modality}
            </Tag>
          ))}
          <span aria-hidden="true" className="model-capability__arrow">
            →
          </span>
          {outputModalities.map((modality) => (
            <Tag
              key={`out-${modality}`}
              className="model-capability__tag model-capability__tag--io"
            >
              {MODALITY_LABELS[modality] ?? modality}
            </Tag>
          ))}
        </span>
        <span className="model-capability__protocols">
          {entryProtocols.map((protocol) => (
            <Tag
              key={protocol}
              className="model-capability__tag model-capability__tag--protocol"
            >
              {ENTRY_PROTOCOL_LABELS[protocol] ?? protocol}
            </Tag>
          ))}
        </span>
      </div>
      <div className="model-capability__row model-capability__row--features">
        {record.supports_tools && (
          <Tag className="model-capability__tag model-capability__tag--feature">
            工具
          </Tag>
        )}
        {record.supports_structured_output && (
          <Tag className="model-capability__tag model-capability__tag--feature">
            结构化输出
          </Tag>
        )}
        <Tag
          className={`model-capability__tag ${
            thinkingEnabled
              ? 'model-capability__tag--on'
              : 'model-capability__tag--off'
          }`}
        >
          {thinkingEnabled ? '思考：开' : '思考：关'}
        </Tag>
        {thinkingEnabled && reasoningEfforts.length > 0 && (
          <span
            className="model-capability__note"
            title={`档位：${reasoningEfforts.join(' · ')}`}
          >
            {`档位：${reasoningEfforts.join(' · ')}`}
          </span>
        )}
      </div>
      <div className="model-capability__meta">
        {hasContext || hasOutput
          ? `上下文 ${formatTokenCount(record.max_context_tokens)} · 输出 ${formatTokenCount(record.max_output_tokens)}`
          : '上下文/输出未限制'}
      </div>
    </div>
  );
}

export function ModelAliasesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const { can } = usePermissions();
  const canManageModel = can('model:manage');
  const canManagePrice = can('model_price:manage');
  const canReadRouteTargets = can('route_target:read');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ModelAliasStatus | undefined>(undefined);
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
    queryFn: () => listModelAliases({ page, pageSize, keyword, status }),
    placeholderData: keepPreviousData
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
        reasoning_efforts: values.reasoning_efforts,
        entry_protocols: values.entry_protocols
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
    {
      title: '名称',
      dataIndex: 'name',
      key: 'name',
      width: 116,
      render: (value: string) => (
        <span className="model-alias-name" title={value}>
          {value}
        </span>
      )
    },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      width: 84,
      ellipsis: true,
      render: (value: string, record) => {
        const provider = value || record.owned_by || '—';
        return (
          <span className="model-alias-provider" title={provider}>
            {provider}
          </span>
        );
      }
    },
    {
      title: '状态',
      key: 'status',
      width: 86,
      align: 'center',
      render: (_, record) => (
        <div className="model-alias-statuses">
          <Tag color={record.status === 'active' ? 'green' : 'default'}>
            {STATUS_LABELS[record.status]}
          </Tag>
          <Tooltip title={LISTING_TOOLTIP}>
            {record.is_listed ? (
              <Tag color="green">已上架</Tag>
            ) : (
              <Tag>未上架</Tag>
            )}
          </Tooltip>
        </div>
      )
    },
    {
      title: '能力摘要',
      key: 'capabilities',
      width: 336,
      render: (_, record) => <CapabilitySummary record={record} />
    },
    {
      title: '当前版本',
      key: 'version',
      width: 64,
      align: 'center',
      render: (_, record) =>
        record.active_version ? record.active_version : '未设置'
    },
    {
      title: '路由数',
      dataIndex: 'target_count',
      key: 'target_count',
      width: 50,
      align: 'center'
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      width: 116,
      render: (value: string) => (
        <span className="model-alias-updated">
          {formatDateTimeShanghai(value, '—').slice(0, 16)}
        </span>
      )
    },
    {
      title: '操作',
      key: 'actions',
      width: 264,
      fixed: 'right',
      render: (_, record) => {
        const actions = [];
        if (canReadRouteTargets) {
          actions.push(
            <Button
              key="routes"
              type="link"
              size="small"
              onClick={() =>
                navigate(`/route-targets?alias_id=${encodeURIComponent(record.id)}`)
              }
            >
              路由配置
            </Button>
          );
        }
        if (canManageModel) {
          actions.push(
            <Button
              key="versions"
              type="link"
              size="small"
              onClick={() => setVersionAlias(record)}
            >
              版本管理
            </Button>
          );
        }
        if (canManagePrice) {
          actions.push(
            <Button
              key="pricing"
              type="link"
              size="small"
              onClick={() => setPricingAlias(record)}
            >
              价格配置
            </Button>
          );
        }
        if (canManageModel) {
          actions.push(
            <Button
              key="edit"
              type="link"
              size="small"
              onClick={() => {
                setEditing(record);
                setFormOpen(true);
              }}
            >
              编辑
            </Button>,
            <Popconfirm
              key="delete"
              title="确认删除该模型别名？"
              description="存在模型路由或价格时无法删除"
              okText="删除"
              cancelText="取消"
              okButtonProps={{ danger: true }}
              onConfirm={() => handleDelete(record)}
            >
              <Button type="link" size="small" danger>
                删除
              </Button>
            </Popconfirm>
          );
        }
        if (actions.length === 0) {
          return '—';
        }
        return (
          <Space size={2} className="model-alias-actions">
            {actions}
          </Space>
        );
      }
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载模型别名列表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar model-alias-toolbar">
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
            setKeyword(searchText.trim());
            setPage(1);
          }}
        />
        {canManageModel && (
          <Button
            type="primary"
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            新建模型别名
          </Button>
        )}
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
        className="model-alias-table"
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无模型别名' }}
        scroll={{ x: 1120 }}
        tableLayout="fixed"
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
