import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Drawer,
  Popconfirm,
  Space,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import { listChannels } from '../../api/channels';
import type { ModelAliasSummary } from '../../api/models';
import {
  createRouteTarget,
  deleteRouteTarget,
  listRouteTargets,
  updateRouteTarget,
  type RouteTargetSummary,
  type RouteTargetTransform
} from '../../api/route-targets';
import { describeApiError, showApiError } from '../../app/feedback';
import { protocolLabel } from '../../utils/protocols';
import {
  RouteTargetFormModal,
  type RouteTargetFormValues
} from './RouteTargetFormModal';

interface RouteTargetsDrawerProps {
  alias: ModelAliasSummary | null;
  onClose: () => void;
}

export function RouteTargetsDrawer({
  alias,
  onClose
}: RouteTargetsDrawerProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<RouteTargetSummary | null>(null);

  const aliasId = alias?.id ?? '';

  const targetsQuery = useQuery({
    queryKey: ['route-targets', aliasId],
    queryFn: () => listRouteTargets(aliasId),
    enabled: alias !== null
  });

  const channelsQuery = useQuery({
    queryKey: ['channels', 'options'],
    queryFn: () => listChannels({ page: 1, pageSize: 100 }),
    enabled: alias !== null
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: RouteTargetSummary | null;
      values: RouteTargetFormValues;
    }) => {
      const input = {
        channel_id: values.channel_id,
        upstream_model: values.upstream_model.trim(),
        priority: values.priority,
        weight: values.weight,
        transform: values.transform,
        capabilities: (values.capabilities ?? []).map((item) => item.trim()),
        protocols: values.protocols
      };
      return record
        ? updateRouteTarget(aliasId, record.id, input)
        : createRouteTarget(aliasId, input);
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (targetId: string) => deleteRouteTarget(aliasId, targetId)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({
      queryKey: ['route-targets', aliasId]
    });
    await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
  };

  const handleSubmit = async (values: RouteTargetFormValues) => {
    if (!alias) {
      return;
    }
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '路由目标已更新' : '路由目标已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新路由目标失败' : '创建路由目标失败'
      );
    }
  };

  const handleDelete = async (record: RouteTargetSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '路由目标已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除路由目标失败');
    }
  };

  const columns: TableProps<RouteTargetSummary>['columns'] = [
    { title: '渠道', dataIndex: 'channel_name', key: 'channel_name' },
    {
      title: '协议',
      dataIndex: 'protocols',
      key: 'protocols',
      render: (value: string[] | undefined) =>
        !value || value.length === 0 ? (
          '—'
        ) : (
          <Space size={[4, 4]} wrap>
            {value.map((code) => (
              <Tag key={code} title={code}>
                {protocolLabel(code)}
              </Tag>
            ))}
          </Space>
        )
    },
    {
      title: '供应商',
      dataIndex: 'provider_code',
      key: 'provider_code'
    },
    {
      title: '上游模型',
      dataIndex: 'upstream_model',
      key: 'upstream_model'
    },
    { title: '优先级', dataIndex: 'priority', key: 'priority' },
    { title: '权重', dataIndex: 'weight', key: 'weight' },
    {
      title: '变换',
      dataIndex: 'transform',
      key: 'transform',
      render: (value: RouteTargetTransform) => value
    },
    {
      title: '能力覆盖',
      dataIndex: 'capabilities',
      key: 'capabilities',
      render: (value: string[]) =>
        value.length > 0 ? (
          <Space size={[4, 4]} wrap>
            {value.map((item) => (
              <Tag key={item}>{item}</Tag>
            ))}
          </Space>
        ) : (
          '—'
        )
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
            title="确认删除该路由目标？"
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

  const listError = targetsQuery.isError
    ? describeApiError(targetsQuery.error, '加载路由目标列表失败')
    : null;

  return (
    <Drawer
      open={alias !== null}
      title={alias ? `${alias.name} · 路由目标` : '路由目标'}
      width={1080}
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
          新建路由目标
        </Button>
      }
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
      <Table<RouteTargetSummary>
        rowKey="id"
        size="small"
        columns={columns}
        dataSource={targetsQuery.data?.items ?? []}
        loading={targetsQuery.isFetching}
        locale={{ emptyText: '暂无路由目标' }}
        pagination={false}
      />
      <RouteTargetFormModal
        open={formOpen}
        record={editing}
        channels={channelsQuery.data?.items ?? []}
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
