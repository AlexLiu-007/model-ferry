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
  type TableProps
} from 'antd';
import { useState } from 'react';
import {
  createProvider,
  deleteProvider,
  listProviders,
  updateProvider,
  type ProviderStatus,
  type ProviderSummary
} from '../../api/providers';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { PAGE_SIZE_OPTIONS, STATUS_OPTIONS } from './constants';
import { ProviderFormModal, type ProviderFormValues } from './ProviderFormModal';

const STATUS_LABELS: Record<ProviderStatus, string> = {
  active: '启用',
  disabled: '停用'
};

export function ProvidersTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('provider:manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ProviderStatus | undefined>(undefined);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ProviderSummary | null>(null);

  const listQuery = useQuery({
    queryKey: ['providers', page, pageSize, keyword, status],
    queryFn: () => listProviders({ page, pageSize, keyword, status })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ProviderSummary | null;
      values: ProviderFormValues;
    }) =>
      record
        ? updateProvider(record.id, {
            name: values.name.trim(),
            status: values.status,
            remark: (values.remark ?? '').trim()
          })
        : createProvider({
            code: values.code.trim(),
            name: values.name.trim(),
            status: values.status,
            remark: (values.remark ?? '').trim()
          })
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteProvider(id)
  });

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ['providers'] });
  };

  const handleSubmit = async (values: ProviderFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '供应商已更新' : '供应商已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, editing ? '更新供应商失败' : '创建供应商失败');
    }
  };

  const handleDelete = async (record: ProviderSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '供应商已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除供应商失败');
    }
  };

  const columns: TableProps<ProviderSummary>['columns'] = [
    { title: '标识', dataIndex: 'code', key: 'code' },
    { title: '名称', dataIndex: 'name', key: 'name' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ProviderStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value] ?? value}
        </Tag>
      )
    },
    ...(canManage
      ? [
          {
            title: '操作',
            key: 'actions',
            render: (_: unknown, record: ProviderSummary) => (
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
                  title="确认删除该供应商？"
                  description="被模型别名引用时无法删除"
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
    ? describeApiError(listQuery.error, '加载供应商列表失败')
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
          placeholder="搜索标识或名称"
          aria-label="搜索供应商"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选供应商状态"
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
            新建供应商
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
      <Table<ProviderSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无供应商' }}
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
        <ProviderFormModal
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
