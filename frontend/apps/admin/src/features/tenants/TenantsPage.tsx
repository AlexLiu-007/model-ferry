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
  Switch,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useEffect, useRef, useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import {
  formatDateTimeShanghai,
  formatMoney
} from '@model-ferry/shared-utils';
import {
  deleteTenantRequest,
  listTenantTreeRequest,
  updateTenantRequest,
  type TenantRecord,
  type TenantStatus,
  type TenantTreeItem,
  type UpdateTenantInput
} from '../../api/tenants';
import {
  resetTenantUserPasswordRequest,
  updateUserRequest,
  type UserRecord,
  type UserStatus
} from '../../api/users';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { tenantDisplayName } from '../../utils/tenant';
import {
  USER_ROLE_LABELS,
  USER_STATUS_LABELS
} from '../users/constants';
import { EnableTenantModal } from './EnableTenantModal';
import { TenantFormModal, type TenantFormValues } from './TenantFormModal';
import { TenantKeysDrawer } from './TenantKeysDrawer';
import { PAGE_SIZE_OPTIONS, TENANT_STATUS_LABELS } from './constants';

interface TenantNode {
  key: string;
  rowType: 'tenant';
  tenant: TenantTreeItem;
  children: UserNode[];
}

interface UserNode {
  key: string;
  rowType: 'user';
  user: UserRecord;
}

type TenantTreeRow = TenantNode | UserNode;

const formatTime = (value: string | null | undefined): string =>
  value ? formatDateTimeShanghai(value, '--') : '--';

export function TenantsPage() {
  const { modal, notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManageTenant = can('tenant:manage');
  const canDeleteTenant = can('tenant:delete');
  const canViewKeys = can('tenant_key:read');
  const canManageUsers = can('user:manage');
  const canViewBalance = can('wallet:read');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<TenantStatus | undefined>(undefined);
  const [editing, setEditing] = useState<TenantRecord | null>(null);
  const [viewingKeys, setViewingKeys] = useState<TenantRecord | null>(null);
  const [enablingTenant, setEnablingTenant] = useState<TenantRecord | null>(
    null
  );
  const [expandedRowKeys, setExpandedRowKeys] = useState<string[]>([]);
  const lastExpandFilterKeyRef = useRef<string | null>(null);
  const filterKey = `${page}|${pageSize}|${keyword}|${status ?? ''}`;

  const listQuery = useQuery({
    queryKey: ['tenants', 'tree', page, pageSize, keyword, status],
    queryFn: () =>
      listTenantTreeRequest({ page, pageSize, keyword, status }),
    placeholderData: keepPreviousData
  });

  useEffect(() => {
    if (!listQuery.data || listQuery.isPlaceholderData) {
      return;
    }
    if (lastExpandFilterKeyRef.current === filterKey) {
      return;
    }
    lastExpandFilterKeyRef.current = filterKey;
    setExpandedRowKeys(
      listQuery.data.items.map((tenant) => `tenant-${tenant.id}`)
    );
  }, [filterKey, listQuery.data, listQuery.isPlaceholderData]);

  const editMutation = useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateTenantInput }) =>
      updateTenantRequest(id, input)
  });
  const statusMutation = useMutation({
    mutationFn: ({
      id,
      status,
      restoreUserIds
    }: {
      id: string;
      status: TenantStatus;
      restoreUserIds?: string[];
    }) =>
      updateTenantRequest(id, {
        status,
        ...(restoreUserIds !== undefined
          ? { restore_user_ids: restoreUserIds }
          : {})
      })
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteTenantRequest(id)
  });
  const userStatusMutation = useMutation({
    mutationFn: ({ id, next }: { id: string; next: UserStatus }) =>
      updateUserRequest(id, { status: next })
  });
  const resetUserPasswordMutation = useMutation({
    mutationFn: (id: string) => resetTenantUserPasswordRequest(id)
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
    const contactEmail = normalizeOptional(values.contact_email) ?? null;
    if (contactEmail !== (editing.contact_email ?? null)) {
      input.contact_email = contactEmail;
    }
    const contactPhone = normalizeOptional(values.contact_phone) ?? null;
    if (contactPhone !== (editing.contact_phone ?? null)) {
      input.contact_phone = contactPhone;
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

  const handleDisable = async (record: TenantRecord) => {
    try {
      await statusMutation.mutateAsync({ id: record.id, status: 'disabled' });
      notification.success({ message: '租户已停用' });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新租户状态失败');
    }
  };

  const handleEnable = async (restoreUserIds: string[]) => {
    if (!enablingTenant) {
      return;
    }
    try {
      await statusMutation.mutateAsync({
        id: enablingTenant.id,
        status: 'active',
        restoreUserIds
      });
      notification.success({ message: '租户已启用' });
      setEnablingTenant(null);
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

  const handleResetUserPassword = async (record: UserRecord) => {
    try {
      await resetUserPasswordMutation.mutateAsync(record.id);
      notification.success({
        message: '临时密码已发送',
        description: `已发送至 ${record.email}，用户登录后需立即修改密码。`
      });
    } catch (error) {
      showApiError(notification, error, '重置密码失败');
    }
  };

  const handleToggleUserStatus = async (
    record: UserRecord,
    active: boolean
  ) => {
    const next: UserStatus = active ? 'active' : 'disabled';
    try {
      await userStatusMutation.mutateAsync({ id: record.id, next });
      notification.success({
        message: next === 'disabled' ? '用户已停用' : '用户已启用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新用户状态失败');
    }
  };

  const columns: TableProps<TenantTreeRow>['columns'] = [
    {
      title: '名称',
      key: 'identity',
      width: 240,
      render: (_, record) => {
        if (record.rowType === 'tenant') {
          return (
            <div className="tenant-tree__identity">
              <span className="tenant-tree__identity-main">
                <strong className="tenant-tree__tenant-name">
                  {tenantDisplayName(
                    record.tenant.name,
                    record.tenant.slug
                  )}
                </strong>
              </span>
              <span className="tenant-tree__identity-meta">
                {record.tenant.slug} · {record.tenant.users.length} 位用户
              </span>
            </div>
          );
        }
        const initial = record.user.display_name.trim().slice(0, 1) || '?';
        return (
          <div className="tenant-tree__identity tenant-tree__identity--user">
            <span className="tenant-tree__identity-main">
              <span className="tenant-tree__avatar" aria-hidden="true">
                {initial.toUpperCase()}
              </span>
              <span className="tenant-tree__user-name">
                {record.user.display_name}
              </span>
              <Tag
                color={record.user.role === 'owner' ? 'blue' : 'cyan'}
                bordered={false}
                className="tenant-tree__role-tag"
              >
                {USER_ROLE_LABELS[record.user.role] ?? record.user.role}
              </Tag>
            </span>
          </div>
        );
      }
    },
    {
      title: '状态',
      key: 'status',
      width: 160,
      render: (_, record) => {
        if (record.rowType === 'tenant') {
          const value = record.tenant.status;
          return (
            <Tag color={value === 'active' ? 'green' : 'default'}>
              {TENANT_STATUS_LABELS[value] ?? value}
            </Tag>
          );
        }
        const { user } = record;
        return (
          <Space size={[4, 4]} wrap>
            <Tag color={user.status === 'active' ? 'green' : 'default'}>
              {USER_STATUS_LABELS[user.status] ?? user.status}
            </Tag>
            {user.disabled_reason === 'manual' && <Tag>手动禁用</Tag>}
            {user.disabled_reason === 'tenant_disabled' && (
              <Tag color="orange">租户禁用连带</Tag>
            )}
          </Space>
        );
      }
    },
    {
      title: '联系人',
      key: 'contact',
      width: 210,
      render: (_, record) => {
        const value =
          record.rowType === 'tenant'
            ? record.tenant.contact_email ?? record.tenant.contact_phone ?? '—'
            : record.user.email;
        return (
          <span className="tenant-tree__contact" title={value}>
            {value}
          </span>
        );
      }
    },
    ...(canViewBalance
      ? [
          {
            title: '余额（元）',
            key: 'balance',
            width: 95,
            render: (
              _: unknown,
              record: TenantTreeRow
            ) =>
              record.rowType === 'tenant'
                ? formatMoney(record.tenant.balance, 'CNY')
                : '—'
          }
        ]
      : []),
    {
      title: '创建时间',
      key: 'time',
      width: 160,
      render: (_, record) => (
        <span className="tenant-tree__time">
          {formatTime(
            record.rowType === 'tenant'
              ? record.tenant.created_at
              : record.user.registered_at
          )}
        </span>
      )
    },
    {
      title: '最近登录',
      key: 'last_login_at',
      width: 145,
      render: (_, record) => (
        <span className="tenant-tree__time">
          {record.rowType === 'user'
            ? formatTime(record.user.last_login_at)
            : '—'}
        </span>
      )
    },
    ...(canManageTenant || canViewKeys || canManageUsers || canDeleteTenant
      ? [
          {
            title: '操作',
            key: 'actions',
            width: 215,
            render: (_: unknown, record: TenantTreeRow) => {
              if (record.rowType === 'user') {
                if (!canManageUsers) {
                  return '—';
                }
                return (
                  <Space size="small">
                    <Switch
                      checked={record.user.status === 'active'}
                      loading={
                        userStatusMutation.isPending &&
                        userStatusMutation.variables?.id === record.user.id
                      }
                      aria-label={`切换 ${record.user.email} 状态`}
                      onChange={(checked) =>
                        void handleToggleUserStatus(record.user, checked)
                      }
                    />
                    {record.user.role === 'owner' && (
                      <Popconfirm
                        title="确认重置租户管理员密码？"
                        description={`将生成临时密码并发送至 ${record.user.email}，用户登录后需立即修改密码。`}
                        okText="确认重置"
                        cancelText="取消"
                        onConfirm={() => handleResetUserPassword(record.user)}
                      >
                        <Button
                          type="link"
                          size="small"
                          loading={
                            resetUserPasswordMutation.isPending &&
                            resetUserPasswordMutation.variables ===
                              record.user.id
                          }
                        >
                          重置密码
                        </Button>
                      </Popconfirm>
                    )}
                  </Space>
                );
              }
              const { tenant } = record;
              return (
                <div className="tenant-tree__actions">
                  {canViewKeys && (
                    <Button
                      type="link"
                      size="small"
                      onClick={() => setViewingKeys(tenant)}
                    >
                      API Key
                    </Button>
                  )}
                  {canManageTenant && (
                    <>
                      <Button
                        type="link"
                        size="small"
                        onClick={() => setEditing(tenant)}
                      >
                        编辑
                      </Button>
                      {tenant.status === 'active' ? (
                        <Button
                          type="link"
                          size="small"
                          className="tenant-tree__warn-action"
                          onClick={() =>
                            modal.confirm({
                              title: '停用租户',
                              content:
                                '停用后将连带禁用该租户下所有启用中的成员；手动禁用的成员保持不变。',
                              okText: '确认停用',
                              cancelText: '取消',
                              okButtonProps: { danger: true },
                              onOk: () => handleDisable(tenant)
                            })
                          }
                        >
                          停用
                        </Button>
                      ) : (
                        <Button
                          type="link"
                          size="small"
                          onClick={() => setEnablingTenant(tenant)}
                        >
                          启用
                        </Button>
                      )}
                    </>
                  )}
                  {canDeleteTenant && (
                    <Popconfirm
                      title="确认删除该租户？"
                      description="删除后不可恢复，存在用户、账本或非零余额时无法删除"
                      okText="删除"
                      cancelText="取消"
                      okButtonProps={{ danger: true }}
                      onConfirm={() => handleDelete(tenant)}
                    >
                      <Button type="link" size="small" danger>
                        删除
                      </Button>
                    </Popconfirm>
                  )}
                </div>
              );
            }
          }
        ]
      : [])
  ];

  const treeData: TenantTreeRow[] = (listQuery.data?.items ?? []).map(
    (tenant) => ({
      key: `tenant-${tenant.id}`,
      rowType: 'tenant',
      tenant,
      children: tenant.users.map((user) => ({
        key: `user-${user.id}`,
        rowType: 'user',
        user
      }))
    })
  );

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载租户与用户列表失败')
    : null;

  return (
    <PageContainer
      title="租户管理"
      subtitle={
        canManageTenant
          ? '查看租户及其用户，支持编辑与启停租户及启停用户；租户注册由门户开放完成'
          : '只读查看租户、联系人与余额信息；租户注册由门户开放完成'
      }
    >
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={handleSearch}
          placeholder="搜索租户名称、Slug、用户邮箱或姓名"
          aria-label="搜索租户或用户"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="租户状态"
          aria-label="筛选租户状态"
          options={[
            { label: '启用', value: 'active' },
            { label: '停用', value: 'disabled' }
          ]}
          onChange={(value) => {
            setStatus(value);
            setKeyword(searchText.trim());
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
      <Table<TenantTreeRow>
        rowKey="key"
        className="tenant-tree-table"
        columns={columns}
        tableLayout="fixed"
        dataSource={treeData}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无租户' }}
        scroll={{ x: 1225 }}
        rowClassName={(record) =>
          record.rowType === 'tenant'
            ? 'tenant-tree__row--tenant'
            : 'tenant-tree__row--user'
        }
        expandable={{
          expandedRowKeys,
          onExpandedRowsChange: (keys) =>
            setExpandedRowKeys(keys.map((key) => String(key)))
        }}
        pagination={{
          current: page,
          pageSize,
          total: listQuery.data?.total ?? 0,
          showSizeChanger: true,
          pageSizeOptions: PAGE_SIZE_OPTIONS,
          showTotal: (total) => `共 ${total} 个租户`,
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
        open={editing !== null}
        record={editing}
        submitting={editMutation.isPending}
        onCancel={() => setEditing(null)}
        onSubmit={handleEditSubmit}
      />
      <TenantKeysDrawer
        tenant={viewingKeys}
        onClose={() => setViewingKeys(null)}
      />
      <EnableTenantModal
        tenant={enablingTenant}
        open={enablingTenant !== null}
        submitting={statusMutation.isPending}
        onCancel={() => setEnablingTenant(null)}
        onSubmit={handleEnable}
      />
    </PageContainer>
  );
}
