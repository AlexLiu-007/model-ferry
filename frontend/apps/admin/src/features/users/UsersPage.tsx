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
import { useMemo, useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { listTenantsRequest } from '../../api/tenants';
import {
  createUserRequest,
  deleteUserRequest,
  listUsersRequest,
  updateUserRequest,
  type CreateUserInput,
  type UpdateUserInput,
  type UserRecord,
  type UserStatus
} from '../../api/users';
import { describeApiError, showApiError } from '../../app/feedback';
import { UserFormModal, type UserFormValues } from './UserFormModal';
import { PAGE_SIZE_OPTIONS, USER_STATUS_LABELS, USER_STATUS_OPTIONS } from './constants';

export function UsersPage() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [status, setStatus] = useState<UserStatus | undefined>(undefined);
  const [createOpen, setCreateOpen] = useState(false);
  const [editing, setEditing] = useState<UserRecord | null>(null);

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'options'],
    queryFn: () => listTenantsRequest({ page: 1, pageSize: 100 })
  });

  const tenantOptions = useMemo(
    () =>
      (tenantsQuery.data?.items ?? []).map((tenant) => ({
        label: `${tenant.name} (${tenant.slug})`,
        value: tenant.id
      })),
    [tenantsQuery.data]
  );

  const listQuery = useQuery({
    queryKey: ['users', page, pageSize, keyword, tenantId, status],
    queryFn: () =>
      listUsersRequest({ page, pageSize, keyword, tenantId, status })
  });

  const createMutation = useMutation({
    mutationFn: (input: CreateUserInput) => createUserRequest(input)
  });
  const editMutation = useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateUserInput }) =>
      updateUserRequest(id, input)
  });
  const statusMutation = useMutation({
    mutationFn: ({ id, next }: { id: string; next: UserStatus }) =>
      updateUserRequest(id, { status: next })
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteUserRequest(id)
  });

  const invalidateList = () =>
    queryClient.invalidateQueries({ queryKey: ['users'] });

  const handleSearch = (value: string) => {
    setKeyword(value.trim());
    setPage(1);
  };

  const handleCreateSubmit = async (values: UserFormValues) => {
    if (!values.tenant_id) {
      return;
    }
    const input: CreateUserInput = {
      tenant_id: values.tenant_id,
      email: values.email.trim(),
      display_name: values.display_name.trim()
    };
    try {
      await createMutation.mutateAsync(input);
      notification.success({ message: '用户已创建' });
      setCreateOpen(false);
      setPage(1);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '创建用户失败');
    }
  };

  const handleEditSubmit = async (values: UserFormValues) => {
    if (!editing) {
      return;
    }
    const input: UpdateUserInput = {};
    if (values.email.trim() !== editing.email) {
      input.email = values.email.trim();
    }
    if (values.display_name.trim() !== editing.display_name) {
      input.display_name = values.display_name.trim();
    }
    if (Object.keys(input).length === 0) {
      setEditing(null);
      return;
    }
    try {
      await editMutation.mutateAsync({ id: editing.id, input });
      notification.success({ message: '用户信息已更新' });
      setEditing(null);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新用户失败');
    }
  };

  const handleToggleStatus = async (record: UserRecord) => {
    const next: UserStatus = record.status === 'active' ? 'disabled' : 'active';
    try {
      await statusMutation.mutateAsync({ id: record.id, next });
      notification.success({
        message: next === 'disabled' ? '用户已停用' : '用户已启用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新用户状态失败');
    }
  };

  const handleDelete = async (record: UserRecord) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '用户已删除' });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '删除用户失败');
    }
  };

  const columns: TableProps<UserRecord>['columns'] = [
    { title: '邮箱', dataIndex: 'email', key: 'email' },
    { title: '显示名称', dataIndex: 'display_name', key: 'display_name' },
    { title: '所属租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: UserStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {USER_STATUS_LABELS[value] ?? value}
        </Tag>
      )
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
                ? '确认停用该用户？'
                : '确认启用该用户？'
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
            title="确认删除该用户？"
            description="被账本记录引用的用户无法删除"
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
    ? describeApiError(listQuery.error, '加载用户列表失败')
    : null;

  return (
    <PageContainer
      title="用户管理"
      subtitle="管理租户下的 C 端用户，不包含密码与登录凭证"
      extra={
        <Button
          type="primary"
          icon={<PlusOutlined aria-hidden="true" />}
          onClick={() => setCreateOpen(true)}
        >
          新建用户
        </Button>
      }
    >
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={handleSearch}
          placeholder="搜索邮箱或显示名称"
          aria-label="搜索用户"
          enterButton="搜索"
        />
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={tenantId}
          placeholder="所属租户"
          aria-label="按租户筛选"
          options={tenantOptions}
          onChange={(value) => {
            setTenantId(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选用户状态"
          options={USER_STATUS_OPTIONS}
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
      <Table<UserRecord>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无用户' }}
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
      <UserFormModal
        mode="create"
        open={createOpen}
        record={null}
        tenantOptions={tenantOptions}
        submitting={createMutation.isPending}
        onCancel={() => setCreateOpen(false)}
        onSubmit={handleCreateSubmit}
      />
      <UserFormModal
        mode="edit"
        open={editing !== null}
        record={editing}
        tenantOptions={tenantOptions}
        submitting={editMutation.isPending}
        onCancel={() => setEditing(null)}
        onSubmit={handleEditSubmit}
      />
    </PageContainer>
  );
}
