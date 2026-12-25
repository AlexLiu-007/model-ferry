import { useQuery } from '@tanstack/react-query';
import { Alert, Drawer, Table, Tag, type TableProps } from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import type { TenantRecord } from '../../api/tenants';
import { listUsersRequest, type UserRecord } from '../../api/users';
import { describeApiError } from '../../app/feedback';
import { tenantDisplayName } from '../../utils/tenant';
import { USER_ROLE_LABELS, USER_STATUS_LABELS } from '../users/constants';

interface TenantMembersDrawerProps {
  tenant: TenantRecord | null;
  onClose: () => void;
}

export function TenantMembersDrawer({
  tenant,
  onClose
}: TenantMembersDrawerProps) {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const membersQuery = useQuery({
    queryKey: ['tenants', 'members', tenant?.id, page, pageSize],
    queryFn: () =>
      listUsersRequest({
        page,
        pageSize,
        tenantId: tenant?.id
      }),
    enabled: tenant !== null
  });

  const columns: TableProps<UserRecord>['columns'] = [
    { title: '邮箱', dataIndex: 'email', key: 'email' },
    { title: '显示名称', dataIndex: 'display_name', key: 'display_name' },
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
      render: (value: UserRecord['status']) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {USER_STATUS_LABELS[value] ?? value}
        </Tag>
      )
    },
    {
      title: '注册时间',
      dataIndex: 'registered_at',
      key: 'registered_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    }
  ];

  const listError = membersQuery.isError
    ? describeApiError(membersQuery.error, '加载成员列表失败')
    : null;

  return (
    <Drawer
      open={tenant !== null}
      title={
        tenant
          ? `${tenantDisplayName(tenant.name, tenant.slug)} · 成员（只读）`
          : '成员'
      }
      width={760}
      onClose={onClose}
      destroyOnHidden
    >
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
        size="small"
        columns={columns}
        dataSource={membersQuery.data?.items ?? []}
        loading={membersQuery.isFetching}
        locale={{ emptyText: '暂无成员' }}
        pagination={{
          current: page,
          pageSize,
          total: membersQuery.data?.total ?? 0,
          showSizeChanger: true,
          pageSizeOptions: [10, 20, 50],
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
    </Drawer>
  );
}
