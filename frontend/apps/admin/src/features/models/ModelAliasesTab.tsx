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
  Card,
  Col,
  Empty,
  Input,
  Pagination,
  Row,
  Select,
  Spin
} from 'antd';
import { useState } from 'react';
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
import { ModelAliasCard } from './ModelAliasCard';
import { ModelDiscountModal } from './ModelDiscountModal';
import { PriceConfigDrawer } from './PriceConfigDrawer';
import { VersionManagerDrawer } from './VersionManagerDrawer';
import { PAGE_SIZE_OPTIONS, STATUS_OPTIONS } from './constants';

export function ModelAliasesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManageModel = can('model:manage');
  const canManagePrice = can('model_price:manage');
  const canReadDiscount = can('model_discount:read');
  const canManageDiscount = can('model_discount:manage');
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
  const [discountAlias, setDiscountAlias] = useState<ModelAliasSummary | null>(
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

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载模型别名列表失败')
    : null;
  const items = listQuery.data?.items ?? [];
  const total = listQuery.data?.total ?? 0;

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
      <Spin spinning={listQuery.isFetching}>
        {items.length === 0 ? (
          <Card className="model-alias-empty-card">
            <Empty description="暂无模型别名" />
          </Card>
        ) : (
          <Row gutter={[16, 16]} className="model-alias-grid">
            {items.map((record) => (
              <Col xs={24} md={12} xxl={8} key={record.id}>
                <ModelAliasCard
                  record={record}
                  canManageModel={canManageModel}
                  canManagePrice={canManagePrice}
                  canReadDiscount={canReadDiscount}
                  canManageDiscount={canManageDiscount}
                  onVersions={setVersionAlias}
                  onPricing={setPricingAlias}
                  onDiscount={setDiscountAlias}
                  onEdit={(alias) => {
                    setEditing(alias);
                    setFormOpen(true);
                  }}
                  onDelete={handleDelete}
                />
              </Col>
            ))}
          </Row>
        )}
      </Spin>
      {total > 0 && (
        <div className="model-alias-pagination">
          <Pagination
            current={page}
            pageSize={pageSize}
            total={total}
            showSizeChanger
            pageSizeOptions={PAGE_SIZE_OPTIONS}
            showTotal={(count) => `共 ${count} 条`}
            onChange={(nextPage, nextPageSize) => {
              if (nextPageSize !== pageSize) {
                setPageSize(nextPageSize);
                setPage(1);
              } else {
                setPage(nextPage);
              }
            }}
          />
        </div>
      )}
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
      <ModelDiscountModal
        alias={discountAlias}
        onClose={() => setDiscountAlias(null)}
      />
    </div>
  );
}
