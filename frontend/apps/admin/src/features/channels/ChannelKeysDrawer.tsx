import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Drawer,
  Popconfirm,
  Select,
  Space,
  Switch,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import {
  createChannelKey,
  deleteChannelKey,
  listChannelKeys,
  updateChannelKey,
  type ChannelKeySummary,
  type ChannelStatus,
  type ChannelSummary,
  type PriorityGroup
} from '../../api/channels';
import { describeApiError, showApiError } from '../../app/feedback';
import { ChannelKeyFormModal, type ChannelKeyFormValues } from './ChannelKeyFormModal';
import { PRIORITY_GROUP_OPTIONS, STATUS_OPTIONS } from './constants';

const { Text } = Typography;

interface ChannelKeysDrawerProps {
  channel: ChannelSummary | null;
  onClose: () => void;
}

const formatTime = (value: string | null | undefined): string =>
  value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '—';

export function ChannelKeysDrawer({ channel, onClose }: ChannelKeysDrawerProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [status, setStatus] = useState<ChannelStatus | undefined>(undefined);
  const [priorityGroup, setPriorityGroup] = useState<PriorityGroup | undefined>(
    undefined
  );
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ChannelKeySummary | null>(null);

  const channelId = channel?.id ?? '';

  const keysQuery = useQuery({
    queryKey: [
      'channel-keys',
      channelId,
      page,
      pageSize,
      status,
      priorityGroup
    ],
    queryFn: () =>
      listChannelKeys(channelId, { page, pageSize, status, priorityGroup }),
    enabled: channel !== null
  });

  const saveMutation = useMutation({
    mutationFn: async ({
      record,
      values
    }: {
      record: ChannelKeySummary | null;
      values: ChannelKeyFormValues;
    }) => {
      const expiresAt = values.expires_at
        ? values.expires_at.toISOString()
        : null;
      if (record) {
        return updateChannelKey(channelId, record.id, {
          label: values.label.trim(),
          priority_group: values.priority_group,
          weight: values.weight,
          status: values.status,
          expires_at: expiresAt,
          ...(values.secret ? { secret: values.secret } : {})
        });
      }
      return createChannelKey(channelId, {
        label: values.label.trim(),
        secret: values.secret ?? '',
        priority_group: values.priority_group,
        weight: values.weight,
        status: values.status,
        ...(expiresAt ? { expires_at: expiresAt } : {})
      });
    }
  });

  const statusMutation = useMutation({
    mutationFn: (input: { keyId: string; status: ChannelStatus }) =>
      updateChannelKey(channelId, input.keyId, { status: input.status })
  });

  const deleteMutation = useMutation({
    mutationFn: (keyId: string) => deleteChannelKey(channelId, keyId)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['channel-keys', channelId] });
    await queryClient.invalidateQueries({ queryKey: ['channels'] });
  };

  const handleSubmit = async (values: ChannelKeyFormValues) => {
    if (!channel) {
      return;
    }
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '密钥已更新' : '密钥已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, editing ? '更新密钥失败' : '创建密钥失败');
    }
  };

  const handleToggle = async (record: ChannelKeySummary) => {
    const next: ChannelStatus = record.status === 'active' ? 'disabled' : 'active';
    try {
      await statusMutation.mutateAsync({ keyId: record.id, status: next });
      notification.success({
        message: next === 'active' ? '密钥已启用' : '密钥已停用'
      });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '更新密钥状态失败');
    }
  };

  const handleDelete = async (record: ChannelKeySummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '密钥已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除密钥失败');
    }
  };

  const columns: TableProps<ChannelKeySummary>['columns'] = [
    { title: '标签', dataIndex: 'label', key: 'label' },
    {
      title: '密钥',
      dataIndex: 'secret_last4',
      key: 'secret_last4',
      render: (value: string) => <Text code>{`••••${value}`}</Text>
    },
    {
      title: '优先级分组',
      dataIndex: 'priority_group',
      key: 'priority_group',
      render: (value: PriorityGroup) => (
        <Tag color={value === 'primary' ? 'blue' : 'orange'}>{value}</Tag>
      )
    },
    { title: '权重', dataIndex: 'weight', key: 'weight' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ChannelStatus, record) => (
        <Space size="small">
          <Switch
            size="small"
            checked={value === 'active'}
            loading={
              statusMutation.isPending &&
              statusMutation.variables?.keyId === record.id
            }
            onChange={() => void handleToggle(record)}
            aria-label={`${record.label} 启停开关`}
          />
          <Tag color={value === 'active' ? 'green' : 'default'}>
            {value === 'active' ? '启用' : '停用'}
          </Tag>
        </Space>
      )
    },
    {
      title: '过期时间',
      dataIndex: 'expires_at',
      key: 'expires_at',
      render: (value: string | null) => formatTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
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
            title="确认删除该密钥？"
            description="删除后使用该密钥的调用将立即失效"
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

  const listError = keysQuery.isError
    ? describeApiError(keysQuery.error, '加载密钥列表失败')
    : null;

  return (
    <Drawer
      open={channel !== null}
      title={channel ? `${channel.name} · 密钥池` : '密钥池'}
      width={940}
      onClose={onClose}
      destroyOnHidden
      extra={
        <Button
          type="primary"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建密钥
        </Button>
      }
    >
      <Space style={{ marginBottom: 12 }} wrap>
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选密钥状态"
          style={{ width: 130 }}
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          value={priorityGroup}
          placeholder="优先级分组"
          aria-label="筛选优先级分组"
          style={{ width: 160 }}
          options={PRIORITY_GROUP_OPTIONS}
          onChange={(value) => {
            setPriorityGroup(value);
            setPage(1);
          }}
        />
      </Space>
      {listError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<ChannelKeySummary>
        rowKey="id"
        size="small"
        columns={columns}
        dataSource={keysQuery.data?.items ?? []}
        loading={keysQuery.isFetching}
        locale={{ emptyText: '暂无密钥' }}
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
      <ChannelKeyFormModal
        open={formOpen}
        record={editing}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </Drawer>
  );
}
