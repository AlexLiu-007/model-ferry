import { PlusOutlined } from '@ant-design/icons';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Input,
  Popconfirm,
  Space,
  Table,
  Tag,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import {
  createAdminUserRequest,
  listAdminUsersRequest,
  resetAdminUserPasswordRequest,
  updateAdminUserRequest,
  type AdminRole,
  type AdminStatus,
  type AdminUserRecord,
  type CreateAdminUserInput,
  type UpdateAdminUserInput
} from '../../api/admin-users';
import { describeApiError, showApiError } from '../../app/feedback';
import { useAuth } from '../../auth/useAuth';
import {
  AdminUserFormModal,
  type AdminUserFormValues
} from './AdminUserFormModal';
import {
  PAGE_SIZE_OPTIONS,
  ROLE_LABELS,
  STATUS_LABELS
} from './constants';
import { ResetPasswordModal } from './ResetPasswordModal';

export function AdminUsersPage() {
  const { user } = useAuth();
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [editing, setEditing] = useState<AdminUserRecord | null>(null);
  const [resetTarget, setResetTarget] = useState<AdminUserRecord | null>(null);

  const listQuery = useQuery({
    queryKey: ['admin-users', page, pageSize, keyword],
    queryFn: () => listAdminUsersRequest({ page, pageSize, keyword })
  });

  const createMutation = useMutation({
    mutationFn: (input: CreateAdminUserInput) => createAdminUserRequest(input)
  });
  const editMutation = useMutation({
    mutationFn: ({
      id,
      input
    }: {
      id: string;
      input: UpdateAdminUserInput;
    }) => updateAdminUserRequest(id, input)
  });
  const statusMutation = useMutation({
    mutationFn: ({
      id,
      status
    }: {
      id: string;
      status: AdminStatus;
    }) => updateAdminUserRequest(id, { status })
  });
  const resetMutation = useMutation({
    mutationFn: ({
      id,
      newPassword
    }: {
      id: string;
      newPassword: string;
    }) => resetAdminUserPasswordRequest(id, newPassword)
  });

  const invalidateList = () =>
    queryClient.invalidateQueries({ queryKey: ['admin-users'] });

  const handleSearch = (value: string) => {
    setKeyword(value.trim());
    setPage(1);
  };

  const handleCreateSubmit = async (values: AdminUserFormValues) => {
    const input: CreateAdminUserInput = {
      username: values.username ?? '',
      email: values.email,
      display_name: values.display_name,
      password: values.password ?? '',
      role: values.role
    };
    try {
      await createMutation.mutateAsync(input);
      notification.success({ message: '管理员已创建' });
      setCreateOpen(false);
      setSearchText('');
      setKeyword('');
      setPage(1);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '创建管理员失败');
    }
  };

  const handleEditSubmit = async (values: AdminUserFormValues) => {
    if (!editing) {
      return;
    }
    const isSelf = Boolean(user && user.id === editing.id);
    const input: UpdateAdminUserInput = {};
    if (values.display_name !== (editing.display_name ?? '')) {
      input.display_name = values.display_name;
    }
    if (values.email !== editing.email) {
      input.email = values.email;
    }
    if (!isSelf && values.role !== editing.role) {
      input.role = values.role;
    }
    if (Object.keys(input).length === 0) {
      setEditing(null);
      return;
    }
    try {
      await editMutation.mutateAsync({ id: editing.id, input });
      notification.success({ message: '管理员信息已更新' });
      setEditing(null);
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新管理员失败');
    }
  };

  const handleToggleStatus = async (
    record: AdminUserRecord,
    status: AdminStatus
  ) => {
    try {
      await statusMutation.mutateAsync({ id: record.id, status });
      notification.success({
        message: status === 'disabled' ? '管理员已停用' : '管理员已启用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新管理员状态失败');
    }
  };

  const handleResetSubmit = async (newPassword: string) => {
    if (!resetTarget) {
      return;
    }
    try {
      await resetMutation.mutateAsync({
        id: resetTarget.id,
        newPassword
      });
      notification.success({
        message: `已重置 ${resetTarget.username} 的密码`
      });
      setResetTarget(null);
    } catch (error) {
      showApiError(notification, error, '重置密码失败');
    }
  };

  const columns: TableProps<AdminUserRecord>['columns'] = [
    {
      title: '用户名',
      dataIndex: 'username',
      key: 'username'
    },
    {
      title: '邮箱',
      dataIndex: 'email',
      key: 'email'
    },
    {
      title: '显示名称',
      dataIndex: 'display_name',
      key: 'display_name',
      render: (value: string | null) => value ?? '--'
    },
    {
      title: '角色',
      dataIndex: 'role',
      key: 'role',
      render: (role: AdminRole) => (
        <Tag
          color={
            role === 'super_admin'
              ? 'purple'
              : role === 'operations'
                ? 'cyan'
                : role === 'finance'
                  ? 'gold'
                  : 'blue'
          }
        >
          {ROLE_LABELS[role] ?? role}
        </Tag>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (status: AdminStatus) => (
        <Tag color={status === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[status] ?? status}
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
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => {
        const isSelf = Boolean(user && user.id === record.id);
        return (
          <Space size="small">
            <Button
              type="link"
              size="small"
              onClick={() => setEditing(record)}
            >
              编辑
            </Button>
            {!isSelf && (
              <>
                <Popconfirm
                  title={
                    record.status === 'active'
                      ? '确认停用该管理员？'
                      : '确认启用该管理员？'
                  }
                  okText="确认"
                  cancelText="取消"
                  onConfirm={() =>
                    handleToggleStatus(
                      record,
                      record.status === 'active' ? 'disabled' : 'active'
                    )
                  }
                >
                  <Button
                    type="link"
                    size="small"
                    danger={record.status === 'active'}
                  >
                    {record.status === 'active' ? '停用' : '启用'}
                  </Button>
                </Popconfirm>
                <Button
                  type="link"
                  size="small"
                  danger
                  onClick={() => setResetTarget(record)}
                >
                  重置密码
                </Button>
              </>
            )}
          </Space>
        );
      }
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载管理员列表失败')
    : null;
  const isEditingSelf = Boolean(editing && user && editing.id === user.id);

  return (
    <PageContainer
      title="管理员账号"
      subtitle="管理运营管理员账号、角色与登录密码"
      extra={
        <Button
          type="primary"
          icon={<PlusOutlined aria-hidden="true" />}
          onClick={() => setCreateOpen(true)}
        >
          新增管理员
        </Button>
      }
    >
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={handleSearch}
          placeholder="搜索用户名、邮箱或显示名称"
          aria-label="搜索管理员账号"
          enterButton="搜索"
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
      <Table<AdminUserRecord>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无管理员账号' }}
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
      <AdminUserFormModal
        mode="create"
        open={createOpen}
        record={null}
        isSelf={false}
        submitting={createMutation.isPending}
        onCancel={() => setCreateOpen(false)}
        onSubmit={handleCreateSubmit}
      />
      <AdminUserFormModal
        mode="edit"
        open={editing !== null}
        record={editing}
        isSelf={isEditingSelf}
        submitting={editMutation.isPending}
        onCancel={() => setEditing(null)}
        onSubmit={handleEditSubmit}
      />
      <ResetPasswordModal
        open={resetTarget !== null}
        username={resetTarget?.username}
        submitting={resetMutation.isPending}
        onCancel={() => setResetTarget(null)}
        onSubmit={handleResetSubmit}
      />
    </PageContainer>
  );
}
