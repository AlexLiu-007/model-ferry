import { PageContainer } from '@model-ferry/shared-ui';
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
import {
  createTenantRateLimit,
  deleteTenantRateLimit,
  listTenantRateLimits,
  updateTenantRateLimit,
  type TenantRateLimitRecord
} from '../../api/tenant-rate-limits';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { PAGE_SIZE_OPTIONS } from '../models/constants';
import {
  TenantRateLimitFormModal,
  type TenantRateLimitFormValues
} from './TenantRateLimitFormModal';

const formatTime = (value: string | null | undefined): string =>
  value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--';

const formatLimit = (value: number | null): string =>
  value === null ? '不限' : String(value);

export function TenantRateLimitsPage() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('tenant_rate_limit:manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<TenantRateLimitRecord | null>(null);

  const listQuery = useQuery({
    queryKey: ['tenant-rate-limits', page, pageSize, keyword],
    queryFn: () => listTenantRateLimits({ page, pageSize, keyword })
  });

  const saveMutation = useMutation({
    mutationFn: async ({
      record,
      values
    }: {
      record: TenantRateLimitRecord | null;
      values: TenantRateLimitFormValues;
    }) => {
      const payload = {
        tenant_id: values.tenant_id,
        alias_id: values.alias_id ?? null,
        rpm_limit: values.rpm_limit ?? null,
        tpm_limit: values.tpm_limit ?? null
      };
      if (record) {
        return updateTenantRateLimit(record.id, payload);
      }
      return createTenantRateLimit(payload);
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteTenantRateLimit(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['tenant-rate-limits'] });
  };

  const handleSubmit = async (values: TenantRateLimitFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '租户限流已更新' : '租户限流已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新租户限流失败' : '创建租户限流失败'
      );
    }
  };

  const handleDelete = async (record: TenantRateLimitRecord) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '租户限流已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除租户限流失败');
    }
  };

  const columns: TableProps<TenantRateLimitRecord>['columns'] = [
    { title: '租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    {
      title: '模型',
      dataIndex: 'model_name',
      key: 'model_name',
      render: (value: string | null) =>
        value ? value : <Tag bordered={false}>全部模型（租户级）</Tag>
    },
    {
      title: 'RPM 限额（次/分钟）',
      dataIndex: 'rpm_limit',
      key: 'rpm_limit',
      render: (value: number | null) => formatLimit(value)
    },
    {
      title: 'TPM 限额（Token/分钟）',
      dataIndex: 'tpm_limit',
      key: 'tpm_limit',
      render: (value: number | null) => formatLimit(value)
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: formatTime
    },
    ...(canManage
      ? [
          {
            title: '操作',
            key: 'actions',
            render: (_: unknown, record: TenantRateLimitRecord) => (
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
                  title="确认删除该租户限流规则？"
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
    ? describeApiError(listQuery.error, '加载租户限流失败')
    : null;

  return (
    <PageContainer
      title="租户限流"
      subtitle="配置租户或租户+模型的 RPM/TPM 限流；未命中规则时按平台统一限流配置执行"
    >
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索租户或模型"
          aria-label="搜索租户限流"
          enterButton="搜索"
        />
        {canManage && (
          <Button
            type="primary"
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            新建租户限流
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
      <Table<TenantRateLimitRecord>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无租户限流规则' }}
        scroll={{ x: 960 }}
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
        <TenantRateLimitFormModal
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
    </PageContainer>
  );
}
