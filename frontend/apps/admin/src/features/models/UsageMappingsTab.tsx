import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Popconfirm,
  Radio,
  Select,
  Space,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import { listBillingItems } from '../../api/billingItems';
import { listModelAliases } from '../../api/models';
import { listProviders } from '../../api/providers';
import {
  applyUsageMappingTemplate,
  deleteUsageMapping,
  getUsageMappingTemplates,
  listUsageMappings,
  updateUsageMapping,
  upsertUsageMapping,
  type UsageMappingStatus,
  type UsageMappingSummary
} from '../../api/usageMappings';
import { describeApiError, showApiError } from '../../app/feedback';
import {
  ApplyTemplateModal,
  type ApplyTemplateFormValues
} from './ApplyTemplateModal';
import {
  UsageMappingFormModal,
  type UsageMappingFormValues
} from './UsageMappingFormModal';
import { PAGE_SIZE_OPTIONS, STATUS_LABELS } from './constants';

type MappingScope = 'provider' | 'alias';

const describeConfig = (config: unknown): string => {
  if (typeof config === 'string') {
    return config;
  }
  const text = JSON.stringify(config ?? {});
  return text.length > 80 ? `${text.slice(0, 77)}...` : text;
};

export function UsageMappingsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [scope, setScope] = useState<MappingScope>('provider');
  const [scopeId, setScopeId] = useState<string | undefined>(undefined);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<UsageMappingSummary | null>(null);
  const [templateOpen, setTemplateOpen] = useState(false);

  const providersQuery = useQuery({
    queryKey: ['providers', 'options'],
    queryFn: () => listProviders({ page: 1, pageSize: 100 })
  });
  const aliasesQuery = useQuery({
    queryKey: ['model-aliases', 'options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });
  const billingItemsQuery = useQuery({
    queryKey: ['billing-items', 'active-options'],
    queryFn: () => listBillingItems({ page: 1, pageSize: 100, status: 'active' })
  });
  const templatesQuery = useQuery({
    queryKey: ['usage-mapping-templates'],
    queryFn: getUsageMappingTemplates
  });

  const listQuery = useQuery({
    queryKey: ['usage-mappings', scope, scopeId, page, pageSize],
    queryFn: () =>
      listUsageMappings({
        page,
        pageSize,
        providerId: scope === 'provider' ? scopeId : undefined,
        aliasId: scope === 'alias' ? scopeId : undefined
      }),
    enabled: Boolean(scopeId)
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values,
      config
    }: {
      record: UsageMappingSummary | null;
      values: UsageMappingFormValues;
      config: unknown;
    }) => {
      if (record) {
        return updateUsageMapping(record.id, {
          config,
          status: values.status
        });
      }
      return upsertUsageMapping({
        ...(scope === 'provider'
          ? { provider_id: scopeId }
          : { alias_id: scopeId }),
        item_code: values.item_code,
        config,
        status: values.status
      });
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteUsageMapping(id)
  });

  const applyMutation = useMutation({
    mutationFn: (values: ApplyTemplateFormValues) =>
      applyUsageMappingTemplate({
        provider_code: values.provider_code,
        ...(values.scope === 'provider'
          ? { provider_id: values.scope_id }
          : { alias_id: values.scope_id })
      })
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['usage-mappings'] });
  };

  const handleSubmit = async (
    values: UsageMappingFormValues,
    config: unknown
  ) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values, config });
      notification.success({
        message: editing ? '用量字段映射已更新' : '用量字段映射已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新用量字段映射失败' : '创建用量字段映射失败'
      );
    }
  };

  const handleDelete = async (record: UsageMappingSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '用量字段映射已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除用量字段映射失败');
    }
  };

  const handleApply = async (values: ApplyTemplateFormValues) => {
    try {
      const result = await applyMutation.mutateAsync(values);
      const count = result.applied ?? result.count ?? 0;
      notification.success({ message: `已应用内置模板（${count} 条映射）` });
      setTemplateOpen(false);
      if (values.scope === scope) {
        setScopeId(values.scope_id);
      } else {
        setScope(values.scope);
        setScopeId(values.scope_id);
      }
      setPage(1);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '应用内置模板失败');
    }
  };

  const columns: TableProps<UsageMappingSummary>['columns'] = [
    { title: '计量项', dataIndex: 'item_code', key: 'item_code' },
    {
      title: '配置摘要',
      dataIndex: 'config',
      key: 'config',
      render: (value: unknown) => {
        const text = describeConfig(value);
        return (
          <span title={typeof value === 'string' ? value : JSON.stringify(value)}>
            {text}
          </span>
        );
      }
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: UsageMappingStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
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
            title="确认删除该用量字段映射？"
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

  const providers = providersQuery.data?.items ?? [];
  const aliases = aliasesQuery.data?.items ?? [];
  const scopeOptions =
    scope === 'provider'
      ? providers.map((provider) => ({
          label: `${provider.name}（${provider.code}）`,
          value: provider.id
        }))
      : aliases.map((alias) => ({
          label: alias.name,
          value: alias.id
        }));

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载用量字段映射列表失败')
    : null;

  return (
    <div>
      <Alert
        type="info"
        showIcon
        message="什么是用量字段映射？"
        description="上游模型返回的 usage 字段各家不同。这里配置「平台计费项 ← 上游 usage / 请求 / 响应字段」的对应关系：网关（及价格试算）按此从上游原始 usage JSON 取数量 × 单价计费。例：OpenAI 文本输入 = prompt_tokens − prompt_tokens_details.cached_tokens；Seedream 输出图片数 = usage.generated_images。未配置/字段缺失的计费项按 0 处理并标记 mapping_miss。"
        style={{ marginBottom: 12 }}
      />
      <div className="admin-users-toolbar">
        <Radio.Group
          value={scope}
          aria-label="映射作用域"
          optionType="button"
          onChange={(event) => {
            setScope(event.target.value as MappingScope);
            setScopeId(undefined);
            setPage(1);
          }}
          options={[
            { label: '供应商', value: 'provider' },
            { label: '模型别名', value: 'alias' }
          ]}
        />
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={scopeId}
          placeholder={scope === 'provider' ? '选择供应商' : '选择模型别名'}
          aria-label="映射作用域对象"
          style={{ width: 260 }}
          options={scopeOptions}
          onChange={(value) => {
            setScopeId(value);
            setPage(1);
          }}
        />
        <Button
          type="primary"
          disabled={!scopeId}
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新增字段映射
        </Button>
        <Button
          disabled={templatesQuery.data?.templates.length === 0}
          onClick={() => setTemplateOpen(true)}
        >
          应用内置模板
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
      <Table<UsageMappingSummary>
        rowKey="id"
        columns={columns}
        dataSource={scopeId ? listQuery.data?.items ?? [] : []}
        loading={Boolean(scopeId) && listQuery.isFetching}
        locale={{
          emptyText: scopeId ? '暂无用量字段映射' : '请选择供应商或模型别名'
        }}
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
      <UsageMappingFormModal
        open={formOpen}
        record={editing}
        billingItems={billingItemsQuery.data?.items ?? []}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      <ApplyTemplateModal
        open={templateOpen}
        templates={templatesQuery.data?.templates ?? []}
        providers={providers}
        aliases={aliases}
        submitting={applyMutation.isPending}
        onCancel={() => setTemplateOpen(false)}
        onSubmit={handleApply}
      />
    </div>
  );
}
