import { PlusOutlined } from '@ant-design/icons';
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
import dayjs from 'dayjs';
import { useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import {
  createTenantRequest,
  deleteTenantRequest,
  listTenantsRequest,
  updateTenantRequest,
  type CreateTenantInput,
  type TenantRecord,
  type TenantStatus,
  type UpdateTenantInput
} from '../../api/tenants';
import { formatAmountYuan } from '../../api/wallets';
import { describeApiError, showApiError } from '../../app/feedback';
import {
  TenantFormModal,
  type TenantFormValues
} from './TenantFormModal';
import { PAGE_SIZE_OPTIONS, TENANT_STATUS_LABELS } from './constants';

export function TenantsPage() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<TenantStatus | undefined>(undefined);
  const [createOpen, setCreateOpen] = useState(false);
  const [editing, setEditing] = useState<TenantRecord | null>(null);

  const listQuery = useQuery({
    queryKey: ['tenants', page, pageSize, keyword, status],
    queryFn: () => listTenantsRequest({ page, pageSize, keyword, status })
  });

  const createMutation = useMutation({
    mutationFn: (input: CreateTenantInput) => createTenantRequest(input)
  });
  const editMutation = useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateTenantInput }) =>
      updateTenantRequest(id, input)
  });
  const statusMutation = useMutation({
    mutationFn: ({ id, next }: { id: string; next: TenantStatus }) =>
      updateTenantRequest(id, { status: next })
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteTenantRequest(id)
  });

  const invalidateList = () =>
    queryClient.invalidateQueries({ queryKey: ['tenants'] });

  const handleSearch = (value: string) => {
    setKeyword(value.trim());
    setPage(1);
  };

  const normalizeOptional = (value?: string) => {
    const trimmed = value?.trim();
    return trimmed ? trimmed : undefined;
  };

  const handleCreateSubmit = async (values: TenantFormValues) => {
    const input: CreateTenantInput = {
      name: values.name.trim(),
      slug: values.slug.trim(),
      contact_email: normalizeOptional(values.contact_email),
      contact_phone: normalizeOptional(values.contact_phone),
      remark: values.remark?.trim()
    };
    try {
      await createMutation.mutateAsync(input);
      notification.success({ message: '租户已创建' });
      setCreateOpen(false);
      setPage(1);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '创建租户失败');
    }
  };

  const handleEditSubmit = async (values: TenantFormValues) => {
    if (!editing) {
      return;
    }
    const input: UpdateTenantInput = {};
    if (values.name.trim() !== editing.name) {
      input.name = values.name.trim();
    }
    if (values.slug.trim() !== editing.slug) {
      input.slug = values.slug.trim();
    }
    if (normalizeOptional(values.contact_email) !== (editing.contact_email ?? undefined)) {
      input.contact_email = normalizeOptional(values.contact_email);
    }
    if (normalizeOptional(values.contact_phone) !== (editing.contact_phone ?? undefined)) {
      input.contact_phone = normalizeOptional(values.contact_phone);
    }
    if ((values.remark ?? '').trim() !== editing.remark) {
      input.remark = (values.remark ?? '').trim();
    }
    if (Object.keys(input).length === 0) {
      setEditing(null);
      return;
    }
    try {
      await editMutation.mutateAsync({ id: editing.id, input });
      notification.success({ message: '租户信息已更新' });
      setEditing(null);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新租户失败');
    }
  };

  const handleToggleStatus = async (record: TenantRecord) => {
    const next: TenantStatus = record.status === 'active' ? 'disabled' : 'active';
    try {
      await statusMutation.mutateAsync({ id: record.id, next });
      notification.success({
        message: next === 'disabled' ? '租户已停用' : '租户已启用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新租户状态失败');
    }
  };

  const handleDelete = async (record: TenantRecord) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '租户已删除' });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '删除租户失败');
    }
  };

  const columns: TableProps<TenantRecord>['columns'] = [
    { title: '租户名称', dataIndex: 'name', key: 'name' },
    { title: 'Slug', dataIndex: 'slug', key: 'slug' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: TenantStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {TENANT_STATUS_LABELS[value] ?? value}
        </Tag>
      )
    },
    {
      title: '联系人',
      key: 'contact',
      render: (_, record) => record.contact_email ?? record.contact_phone ?? '--'
    },
    {
      title: '余额（元）',
      dataIndex: 'balance',
      key: 'balance',
      render: (value: number) => formatAmountYuan(value)
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button type="link" size="small" onClick={() => setEditing(record)}>
            编辑
          </Button>
          <Popconfirm
            title={
              record.status === 'active'
                ? '确认停用该租户？'
                : '确认启用该租户？'
            }
            okText="确认"
            cancelText="取消"
            onConfirm={() => handleToggleStatus(record)}
          >
            <Button
              type="link"
              size="small"
              danger={record.status === 'active'}
            >
              {record.status === 'active' ? '停用' : '启用'}
            </Button>
          </Popconfirm>
          <Popconfirm
            title="确认删除该租户？"
            description="删除后不可恢复，存在用户、账本或非零余额时无法删除"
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
    ? describeApiError(listQuery.error, '加载租户列表失败')
    : null;

  return (
    <PageContainer
      title="租户管理"
      subtitle="管理计费主体及其基础信息与状态"
      extra={
        <Button
          type="primary"
          icon={<PlusOutlined aria-hidden="true" />}
          onClick={() => setCreateOpen(true)}
        >
          新建租户
        </Button>
      }
    >
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={handleSearch}
          placeholder="搜索名称或 Slug"
          aria-label="搜索租户"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选租户状态"
          options={[
            { label: '启用', value: 'active' },
            { label: '停用', value: 'disabled' }
          ]}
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
      <Table<TenantRecord>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无租户' }}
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
      <TenantFormModal
        mode="create"
        open={createOpen}
        record={null}
        submitting={createMutation.isPending}
        onCancel={() => setCreateOpen(false)}
        onSubmit={handleCreateSubmit}
      />
      <TenantFormModal
        mode="edit"
        open={editing !== null}
        record={editing}
        submitting={editMutation.isPending}
        onCancel={() => setEditing(null)}
        onSubmit={handleEditSubmit}
      />
    </PageContainer>
  );
}
