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
import { useState } from 'react';
import {
  createPrice,
  deletePrice,
  listPrices,
  updatePrice,
  type ModelPriceSummary
} from '../../api/prices';
import { listModelAliases } from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';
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

  const listQuery = useQuery({
    queryKey: ['model-prices', page, pageSize, keyword],
    queryFn: () => listPrices({ page, pageSize, keyword })
  });

  const modelsQuery = useQuery({
    queryKey: ['model-aliases', 'options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ModelPriceSummary | null;
      values: PriceFormValues;
    }) => {
      const input = {
        currency: values.currency.trim().toUpperCase(),
        sale_input_per_million: values.sale_input_per_million,
        sale_output_per_million: values.sale_output_per_million,
        sale_cached_input_per_million: values.sale_cached_input_per_million,
        sale_cache_write_per_million: values.sale_cache_write_per_million,
        sale_reasoning_per_million: values.sale_reasoning_per_million,
        cost_input_per_million: values.cost_input_per_million,
        cost_output_per_million: values.cost_output_per_million,
        cost_cached_input_per_million: values.cost_cached_input_per_million,
        cost_cache_write_per_million: values.cost_cache_write_per_million,
        cost_reasoning_per_million: values.cost_reasoning_per_million,
        per_request: values.per_request
      };
      return record
        ? updatePrice(record.id, input)
        : createPrice({ alias_id: values.alias_id, ...input });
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
    { title: '别名', dataIndex: 'alias_name', key: 'alias_name' },
    { title: '币种', dataIndex: 'currency', key: 'currency' },
    {
      title: '售价 · 输入（/百万 token）',
      dataIndex: 'sale_input_per_million',
      key: 'sale_input_per_million'
    },
    {
      title: '售价 · 输出（/百万 token）',
      dataIndex: 'sale_output_per_million',
      key: 'sale_output_per_million'
    },
    {
      title: '每请求固定费（微单位/次）',
      dataIndex: 'per_request',
      key: 'per_request'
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
          placeholder="搜索别名或币种"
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
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </div>
  );
}
