import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Input,
  Select,
  Switch,
  Table,
  Tag,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useMemo, useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { listTenantsRequest } from '../../api/tenants';
import { listUsersRequest, updateUserRequest, type UserRecord, type UserStatus } from '../../api/users';
import { tenantOptionLabel } from '../../utils/tenant';
import { describeApiError, showApiError } from '../../app/feedback';
import {
  PAGE_SIZE_OPTIONS,
  USER_ROLE_LABELS,
  USER_STATUS_LABELS,
  USER_STATUS_OPTIONS
} from './constants';

export function UsersPage() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [status, setStatus] = useState<UserStatus | undefined>(undefined);

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'options'],
    queryFn: () => listTenantsRequest({ page: 1, pageSize: 100 })
  });

  const tenantOptions = useMemo(
    () =>
      (tenantsQuery.data?.items ?? []).map((tenant) => ({
        label: tenantOptionLabel(tenant),
        value: tenant.id
      })),
    [tenantsQuery.data]
  );

  const listQuery = useQuery({
    queryKey: ['users', page, pageSize, keyword, tenantId, status],
    queryFn: () =>
      listUsersRequest({ page, pageSize, keyword, tenantId, status })
  });

  const statusMutation = useMutation({
    mutationFn: ({ id, next }: { id: string; next: UserStatus }) =>
      updateUserRequest(id, { status: next })
  });

  const handleSearch = (value: string) => {
    setKeyword(value.trim());
    setPage(1);
  };

  const handleToggleStatus = async (record: UserRecord, active: boolean) => {
    const next: UserStatus = active ? 'active' : 'disabled';
    try {
      await statusMutation.mutateAsync({ id: record.id, next });
      notification.success({
        message: next === 'disabled' ? '用户已停用' : '用户已启用'
      });
      await queryClient.invalidateQueries({ queryKey: ['users'] });
    } catch (error) {
      showApiError(notification, error, '更新用户状态失败');
    }
  };

  const columns: TableProps<UserRecord>['columns'] = [
    { title: '邮箱', dataIndex: 'email', key: 'email' },
    { title: '显示名称', dataIndex: 'display_name', key: 'display_name' },
    { title: '所属租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    {
      title: '角色',
      dataIndex: 'role',
      key: 'role',
      render: (value: UserRecord['role']) => (
        <Tag color={value === 'owner' ? 'blue' : 'default'}>
          {USER_ROLE_LABELS[value] ?? value}
        </Tag>
      )
    },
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
      title: '禁用原因',
      dataIndex: 'disabled_reason',
      key: 'disabled_reason',
      render: (value: UserRecord['disabled_reason']) => {
        if (value === 'manual') {
          return <Tag>手动禁用</Tag>;
        }
        if (value === 'tenant_disabled') {
          return <Tag color="orange">租户禁用连带</Tag>;
        }
        return '—';
      }
    },
    {
      title: '注册时间',
      dataIndex: 'registered_at',
      key: 'registered_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    },
    {
      title: '最近登录',
      dataIndex: 'last_login_at',
      key: 'last_login_at',
      render: (value: string | null) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    },
    {
      title: '启停',
      key: 'actions',
      render: (_, record) => (
        <Switch
          checked={record.status === 'active'}
          loading={
            statusMutation.isPending &&
            statusMutation.variables?.id === record.id
          }
          aria-label={`切换 ${record.email} 状态`}
          onChange={(checked) => void handleToggleStatus(record, checked)}
        />
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载用户列表失败')
    : null;

  return (
    <PageContainer
      title="用户管理"
      subtitle="只读查看租户用户，支持启用或停用账号；用户由门户注册或邀请产生"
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
    </PageContainer>
  );
}
