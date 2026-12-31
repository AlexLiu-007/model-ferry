import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Form,
  Input,
  InputNumber,
  Modal,
  Select,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import {
  listModelAliases,
  updateModelAlias,
  type ModelAliasStatus,
  type ModelAliasSummary
} from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';
import { formHelp } from '../../components/formHelp';
import {
  MULTIPLIER_MAX,
  MULTIPLIER_MIN,
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS,
  formatMultiplier
} from './constants';

interface DiscountFormValues {
  discount: number;
}

export function ModelDiscountsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ModelAliasStatus | undefined>(undefined);
  const [editing, setEditing] = useState<ModelAliasSummary | null>(null);
  const [form] = Form.useForm<DiscountFormValues>();

  const listQuery = useQuery({
    queryKey: ['model-aliases', page, pageSize, keyword, status],
    queryFn: () => listModelAliases({ page, pageSize, keyword, status })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      id,
      discount
    }: {
      id: string;
      discount: number;
    }) =>
      updateModelAlias(id, {
        discount_bp: Math.round(discount * 10000)
      })
  });

  const openEditor = (record: ModelAliasSummary) => {
    setEditing(record);
    form.setFieldsValue({
      discount: (record.discount_bp ?? 10000) / 10000
    });
  };

  const columns: TableProps<ModelAliasSummary>['columns'] = [
    { title: '模型别名', dataIndex: 'name', key: 'name' },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      render: (value: string | null) => value || '—'
    },
    {
      title: '默认折扣',
      dataIndex: 'discount_bp',
      key: 'discount_bp',
      render: (value: number | undefined) => formatMultiplier(value ?? 10000)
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
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Button type="link" size="small" onClick={() => openEditor(record)}>
          设置折扣
        </Button>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载模型折扣失败')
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
          placeholder="搜索模型名称或供应商"
          aria-label="搜索模型折扣"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选模型折扣状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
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
        locale={{ emptyText: '暂无模型' }}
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
      <Modal
        open={editing !== null}
        title={editing ? `设置模型折扣 · ${editing.name}` : '设置模型折扣'}
        okText="保存"
        cancelText="取消"
        confirmLoading={saveMutation.isPending}
        onCancel={() => setEditing(null)}
        onOk={() => form.submit()}
        destroyOnHidden
      >
        <Form
          form={form}
          layout="vertical"
          requiredMark={false}
          onFinish={async (values) => {
            if (!editing) {
              return;
            }
            try {
              await saveMutation.mutateAsync({
                id: editing.id,
                discount: values.discount
              });
              notification.success({ message: '模型折扣已更新' });
              setEditing(null);
              await queryClient.invalidateQueries({
                queryKey: ['model-aliases']
              });
            } catch (error) {
              showApiError(notification, error, '更新模型折扣失败');
            }
          }}
        >
          <Form.Item
            label="默认折扣"
            name="discount"
            tooltip={formHelp(
              '1.0 表示无折扣；0.8 表示 8 折。仅在未命中租户折扣时生效。',
              340
            )}
            rules={[
              { required: true, message: '请输入折扣' },
              {
                type: 'number',
                min: MULTIPLIER_MIN,
                max: MULTIPLIER_MAX,
                message: '折扣需在 0.0001 到 10.0 之间'
              },
              {
                validator: (_, value: number | undefined) => {
                  if (value === undefined || value === null) {
                    return Promise.resolve();
                  }
                  if (
                    Math.abs(value * 10000 - Math.round(value * 10000)) >=
                    1e-6
                  ) {
                    return Promise.reject(new Error('折扣最多 4 位小数'));
                  }
                  return Promise.resolve();
                }
              }
            ]}
          >
            <InputNumber
              step={0.0001}
              precision={4}
              style={{ width: '100%' }}
              aria-label="模型默认折扣"
              placeholder="1.0"
            />
          </Form.Item>
        </Form>
      </Modal>
    </div>
  );
}
