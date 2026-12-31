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
import {
  createTenantDiscounts,
  deleteTenantDiscountBatch,
  listTenantDiscounts,
  updateTenantDiscountBatch,
  type TenantDiscountGroup,
  type TenantDiscountStatus
} from '../../api/tenant-discounts';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import {
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS,
  formatMultiplier
} from './constants';
import {
  TenantDiscountFormModal,
  type TenantDiscountFormValues
} from './TenantDiscountFormModal';

const MAX_VISIBLE_MODELS = 2;

export function TenantDiscountsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('tenant_discount:manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<TenantDiscountStatus | undefined>(
    undefined
  );
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<TenantDiscountGroup | null>(null);

  const listQuery = useQuery({
    queryKey: ['tenant-discounts', page, pageSize, keyword, status],
    queryFn: () => listTenantDiscounts({ page, pageSize, keyword, status }),
    placeholderData: keepPreviousData
  });

  const saveMutation = useMutation({
    mutationFn: async ({
      record,
      values
    }: {
      record: TenantDiscountGroup | null;
      values: TenantDiscountFormValues;
    }) => {
      const discountBp = Math.round(values.discount * 10000);
      const aliasIds = values.alias_ids ?? [];
      if (record) {
        await updateTenantDiscountBatch(record.batch_id, {
          tenant_id: values.tenant_id,
          alias_ids: aliasIds,
          channel_id: values.channel_id ?? null,
          channel_key_id: values.channel_key_id ?? null,
          discount_bp: discountBp,
          status: values.status
        });
        return;
      }
      await createTenantDiscounts({
        tenant_id: values.tenant_id,
        alias_ids: aliasIds,
        channel_id: values.channel_id ?? null,
        channel_key_id: values.channel_key_id ?? null,
        discount_bp: discountBp,
        status: values.status
      });
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (batchId: string) => deleteTenantDiscountBatch(batchId)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['tenant-discounts'] });
  };

  const handleSubmit = async (values: TenantDiscountFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '租户折扣已更新' : '租户折扣已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新租户折扣失败' : '创建租户折扣失败'
      );
    }
  };

  const handleDelete = async (record: TenantDiscountGroup) => {
    try {
      await deleteMutation.mutateAsync(record.batch_id);
      notification.success({ message: '租户折扣已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除租户折扣失败');
    }
  };

  const columns: TableProps<TenantDiscountGroup>['columns'] = [
    { title: '租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    {
      title: '模型',
      dataIndex: 'models',
      key: 'models',
      width: 260,
      render: (_, record) => {
        const modelNames = record.models.map((model) => model.model_name);
        const hiddenNames = modelNames.slice(MAX_VISIBLE_MODELS);
        return (
          <Space size={[4, 4]} wrap>
            {modelNames.slice(0, MAX_VISIBLE_MODELS).map((name) => (
              <Tag key={name} bordered={false}>
                {name}
              </Tag>
            ))}
            {hiddenNames.length > 0 && (
              <Tooltip title={hiddenNames.join('、')}>
                <Tag bordered={false}>+{hiddenNames.length}</Tag>
              </Tooltip>
            )}
          </Space>
        );
      }
    },
    {
      title: '渠道',
      dataIndex: 'channel_name',
      key: 'channel_name',
      render: (value: string | null) => value || '不限'
    },
    {
      title: '上游 Key',
      dataIndex: 'channel_key_label',
      key: 'channel_key_label',
      render: (value: string | null) => value || '不限'
    },
    {
      title: '折扣',
      dataIndex: 'discount_bp',
      key: 'discount_bp',
      render: (value: number) => formatMultiplier(value)
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: TenantDiscountStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    ...(canManage
      ? [
          {
            title: '操作',
            key: 'actions',
            render: (_: unknown, record: TenantDiscountGroup) => (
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
                  title={`确认删除该租户折扣（含 ${record.models.length} 个模型）？`}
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
        ]
      : [])
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载租户折扣失败')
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
          placeholder="搜索租户、模型、渠道或上游 Key"
          aria-label="搜索租户折扣"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选租户折扣状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setKeyword(searchText.trim());
            setPage(1);
          }}
        />
        {canManage && (
          <Button
            type="primary"
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            新建租户折扣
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
      <Table<TenantDiscountGroup>
        rowKey="batch_id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无租户折扣' }}
        scroll={{ x: 1080 }}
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
      {canManage && (
        <TenantDiscountFormModal
          open={formOpen}
          record={editing}
          submitting={saveMutation.isPending}
          onCancel={() => {
            setFormOpen(false);
            setEditing(null);
          }}
          onSubmit={handleSubmit}
        />
      )}
    </div>
  );
}
