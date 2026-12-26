import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Input,
  Popconfirm,
  Space,
  Table,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import { listBillingItems } from '../../api/billingItems';
import { listBillingSchedules } from '../../api/billingSchedules';
import { listModelAliases } from '../../api/models';
import {
  createPrice,
  deletePrice,
  listPrices,
  updatePrice,
  type ModelPriceSummary
} from '../../api/prices';
import { describeApiError, showApiError } from '../../app/feedback';
import { BillingPreviewDrawer } from './BillingPreviewDrawer';
import { PriceFormModal, type PriceFormValues } from './PriceFormModal';
import { PAGE_SIZE_OPTIONS } from './constants';

export function PricesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ModelPriceSummary | null>(null);
  const [previewing, setPreviewing] = useState<ModelPriceSummary | null>(null);

  const listQuery = useQuery({
    queryKey: ['model-prices', page, pageSize, keyword],
    queryFn: () => listPrices({ page, pageSize, keyword })
  });

  const modelsQuery = useQuery({
    queryKey: ['model-aliases', 'options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });

  const billingItemsQuery = useQuery({
    queryKey: ['billing-items', 'active-options'],
    queryFn: () =>
      listBillingItems({ page: 1, pageSize: 100, status: 'active' })
  });

  const schedulesQuery = useQuery({
    queryKey: ['billing-schedules'],
    queryFn: listBillingSchedules
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ModelPriceSummary | null;
      values: PriceFormValues;
    }) => {
      const body = {
        currency: values.currency,
        tier_scheme: values.tier_scheme,
        schedule_id: values.schedule_id,
        items: values.items
      };
      return record
        ? updatePrice(record.id, body)
        : createPrice({ alias_id: values.alias_id, ...body });
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deletePrice(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['model-prices'] });
  };

  const handleSubmit = async (values: PriceFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '模型价格已更新' : '模型价格已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新模型价格失败' : '创建模型价格失败'
      );
    }
  };

  const handleDelete = async (record: ModelPriceSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '模型价格已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除模型价格失败');
    }
  };

  const columns: TableProps<ModelPriceSummary>['columns'] = [
    { title: '模型别名', dataIndex: 'alias_name', key: 'alias_name' },
    { title: '币种', dataIndex: 'currency', key: 'currency' },
    {
      title: '时段规则',
      key: 'schedule_name',
      render: (_, record) => record.schedule_name ?? '不使用'
    },
    {
      title: '档位数',
      key: 'tier_count',
      render: (_, record) => record.tier_scheme?.levels?.length ?? 0
    },
    {
      title: '计量项数',
      key: 'item_count',
      render: (_, record) => record.items?.length ?? 0
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => setPreviewing(record)}
          >
            试算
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
            title="确认删除该模型价格？"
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
    ? describeApiError(listQuery.error, '加载模型价格列表失败')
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
          placeholder="搜索模型别名或币种"
          aria-label="搜索模型价格"
          enterButton="搜索"
        />
        <Button
          type="primary"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建价格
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
      <Table<ModelPriceSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无模型价格' }}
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
      <PriceFormModal
        open={formOpen}
        record={editing}
        models={modelsQuery.data?.items ?? []}
        billingItems={billingItemsQuery.data?.items ?? []}
        schedules={schedulesQuery.data ?? []}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      {previewing && (
        <BillingPreviewDrawer
          record={previewing}
          onClose={() => setPreviewing(null)}
        />
      )}
    </div>
  );
}
