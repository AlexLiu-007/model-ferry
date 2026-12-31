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
  type TableProps
} from 'antd';
import { useState } from 'react';
import {
  createBillingItem,
  deleteBillingItem,
  listBillingItems,
  updateBillingItem,
  type BillingItemStatus,
  type BillingItemSummary
} from '../../api/billingItems';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import {
  BillingItemFormModal,
  type BillingItemFormValues
} from './BillingItemFormModal';
import { BillingItemMappingDrawer } from './BillingItemMappingDrawer';
import {
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS
} from '../models/constants';

export function BillingItemsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('billing_item:manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<BillingItemStatus | undefined>(
    undefined
  );
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<BillingItemSummary | null>(null);
  const [mappingItem, setMappingItem] = useState<BillingItemSummary | null>(
    null
  );

  const listQuery = useQuery({
    queryKey: ['billing-items', page, pageSize, keyword, status],
    queryFn: () =>
      listBillingItems({ page, pageSize, keyword, status }),
    placeholderData: keepPreviousData
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: BillingItemSummary | null;
      values: BillingItemFormValues;
    }) => {
      if (record) {
        return updateBillingItem(record.id, {
          name: values.name.trim(),
          unit: values.unit,
          category: values.category,
          description: (values.description ?? '').trim(),
          status: values.status ?? record.status
        });
      }
      return createBillingItem({
        code: values.code.trim(),
        name: values.name.trim(),
        unit: values.unit,
        category: values.category,
        description: (values.description ?? '').trim()
      });
    }
  });

  const toggleMutation = useMutation({
    mutationFn: ({
      id,
      nextStatus
    }: {
      id: string;
      nextStatus: BillingItemStatus;
    }) => updateBillingItem(id, { status: nextStatus })
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteBillingItem(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['billing-items'] });
  };

  const handleSubmit = async (values: BillingItemFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '计量项已更新' : '计量项已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新计量项失败' : '创建计量项失败'
      );
    }
  };

  const handleToggle = async (record: BillingItemSummary) => {
    try {
      await toggleMutation.mutateAsync({
        id: record.id,
        nextStatus: record.status === 'active' ? 'disabled' : 'active'
      });
      notification.success({
        message: record.status === 'active' ? '计量项已停用' : '计量项已启用'
      });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '更新计量项状态失败');
    }
  };

  const handleDelete = async (record: BillingItemSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '计量项已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除计量项失败');
    }
  };

  const columns: TableProps<BillingItemSummary>['columns'] = [
    { title: '编码', dataIndex: 'code', key: 'code' },
    { title: '名称', dataIndex: 'name', key: 'name' },
    { title: '单位', dataIndex: 'unit', key: 'unit' },
    { title: '分类', dataIndex: 'category', key: 'category' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: BillingItemStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    {
      title: '描述',
      dataIndex: 'description',
      key: 'description',
      render: (value: string) => value || '--'
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => setMappingItem(record)}
          >
            映射
          </Button>
          {canManage && (
            <>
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
              <Button
                type="link"
                size="small"
                onClick={() => void handleToggle(record)}
              >
                {record.status === 'active' ? '停用' : '启用'}
              </Button>
              <Popconfirm
                title="确认删除该计量项？"
                description="被用量字段映射或价格明细引用时无法删除"
                okText="删除"
                cancelText="取消"
                okButtonProps={{ danger: true }}
                onConfirm={() => handleDelete(record)}
              >
                <Button type="link" size="small" danger>
                  删除
                </Button>
              </Popconfirm>
            </>
          )}
        </Space>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载计量项列表失败')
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
          placeholder="搜索计量项编码或名称"
          aria-label="搜索计量项"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选计量项状态"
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
            新建计量项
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
      <Table<BillingItemSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无计量项' }}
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
        <BillingItemFormModal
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
      <BillingItemMappingDrawer
        item={mappingItem}
        onClose={() => setMappingItem(null)}
      />
    </div>
  );
}
