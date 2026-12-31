import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Alert, App, Drawer, Select, Space, Switch, Table, Tag, type TableProps } from 'antd';
import { useEffect, useState } from 'react';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  listTenantKeys,
  updateTenantKey,
  type VirtualKeyStatus,
  type VirtualKeySummary
} from '../../api/keys';
import type { TenantRecord } from '../../api/tenants';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { tenantDisplayName } from '../../utils/tenant';

interface TenantKeysDrawerProps {
  tenant: TenantRecord | null;
  onClose: () => void;
}

const formatTime = (value: string | null | undefined): string =>
  value ? formatDateTimeShanghai(value, '--') : '--';

export function TenantKeysDrawer({ tenant, onClose }: TenantKeysDrawerProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('tenant_key:manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [status, setStatus] = useState<VirtualKeyStatus | undefined>(undefined);

  useEffect(() => {
    setPage(1);
    setStatus(undefined);
  }, [tenant?.id]);

  const keysQuery = useQuery({
    queryKey: ['tenants', 'keys', tenant?.id, page, pageSize, status],
    queryFn: () =>
      listTenantKeys(tenant?.id ?? '', { page, pageSize, status }),
    enabled: tenant !== null
  });

  const statusMutation = useMutation({
    mutationFn: (input: { keyId: string; status: VirtualKeyStatus }) =>
      updateTenantKey(tenant?.id ?? '', input.keyId, { status: input.status })
  });

  const invalidateList = () =>
    queryClient.invalidateQueries({ queryKey: ['tenants', 'keys'] });

  const handleToggle = async (record: VirtualKeySummary) => {
    const next: VirtualKeyStatus =
      record.status === 'active' ? 'disabled' : 'active';
    try {
      await statusMutation.mutateAsync({ keyId: record.id, status: next });
      notification.success({
        message: next === 'active' ? 'Key 已启用' : 'Key 已停用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新 Key 状态失败');
    }
  };

  const columns: TableProps<VirtualKeySummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    { title: '前缀', dataIndex: 'key_prefix', key: 'key_prefix' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: VirtualKeyStatus, record) => (
        <Space size="small">
          {canManage && (
            <Switch
              size="small"
              checked={value === 'active'}
              loading={
                statusMutation.isPending &&
                statusMutation.variables?.keyId === record.id
              }
              onChange={() => void handleToggle(record)}
              aria-label={`${record.name} 启停开关`}
            />
          )}
          <Tag color={value === 'active' ? 'green' : 'default'}>
            {value === 'active' ? '启用' : '停用'}
          </Tag>
        </Space>
      )
    },
    { title: '创建者', dataIndex: 'created_by_name', key: 'created_by_name' },
    {
      title: '分配对象',
      dataIndex: 'assigned_user_name',
      key: 'assigned_user_name',
      render: (value: string | null) => value ?? '—'
    },
    {
      title: '最近使用',
      dataIndex: 'last_used_at',
      key: 'last_used_at',
      render: (value: string | null) => formatTime(value)
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) => formatTime(value)
    }
  ];

  const listError = keysQuery.isError
    ? describeApiError(keysQuery.error, '加载 API Key 列表失败')
    : null;

  return (
    <Drawer
      open={tenant !== null}
      title={
        tenant
          ? `${tenantDisplayName(tenant.name, tenant.slug)} · API Key`
          : 'API Key'
      }
      width={860}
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
      <Space style={{ marginBottom: 12 }}>
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选 Key 状态"
          style={{ width: 120 }}
          options={[
            { label: '启用', value: 'active' },
            { label: '停用', value: 'disabled' }
          ]}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
      </Space>
      <Table<VirtualKeySummary>
        rowKey="id"
        size="small"
        columns={columns}
        dataSource={keysQuery.data?.items ?? []}
        loading={keysQuery.isFetching}
        locale={{ emptyText: '暂无 API Key' }}
        pagination={{
          current: page,
          pageSize,
          total: keysQuery.data?.total ?? 0,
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
