import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Popconfirm,
  Select,
  Space,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import { listChannels } from '../../api/channels';
import { listModelAliases } from '../../api/models';
import {
  createRouteTarget,
  deleteRouteTarget,
  listRouteTargets,
  updateRouteTarget,
  type RouteTargetSummary
} from '../../api/route-targets';
import { describeApiError, showApiError } from '../../app/feedback';
import { protocolLabel } from '../../utils/protocols';
import {
  RouteTargetFormModal,
  type RouteTargetFormValues
} from './RouteTargetFormModal';

export function RouteTargetsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [aliasId, setAliasId] = useState<string | undefined>(undefined);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<RouteTargetSummary | null>(null);

  const aliasesQuery = useQuery({
    queryKey: ['model-aliases', 'options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });

  const channelsQuery = useQuery({
    queryKey: ['channels', 'options'],
    queryFn: () => listChannels({ page: 1, pageSize: 100 })
  });

  const targetsQuery = useQuery({
    queryKey: ['route-targets', aliasId],
    queryFn: () => listRouteTargets(aliasId ?? ''),
    enabled: Boolean(aliasId)
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: RouteTargetSummary | null;
      values: RouteTargetFormValues;
    }) => {
      const currentAliasId = aliasId ?? '';
      const input = {
        channel_id: values.channel_id,
        upstream_model: values.upstream_model.trim(),
        priority: values.priority,
        weight: values.weight,
        transform: values.transform,
        capabilities: values.capabilities ?? [],
        protocols: values.protocols
      };
      return record
        ? updateRouteTarget(currentAliasId, record.id, input)
        : createRouteTarget(currentAliasId, input);
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (targetId: string) =>
      deleteRouteTarget(aliasId ?? '', targetId)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['route-targets', aliasId] });
    await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
  };

  const handleSubmit = async (values: RouteTargetFormValues) => {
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
        !value || value.length === 0
          ? '--'
          : value.map((code) => (
              <Tag key={code} title={code}>
                {protocolLabel(code)}
              </Tag>
            ))
    },
    {
      title: '供应商协议',
      dataIndex: 'provider_code',
      key: 'provider_code',
      render: (value: string) => value || '--'
    },
    { title: '上游模型', dataIndex: 'upstream_model', key: 'upstream_model' },
    { title: '优先级', dataIndex: 'priority', key: 'priority' },
    { title: '权重', dataIndex: 'weight', key: 'weight' },
    {
      title: '变换',
      dataIndex: 'transform',
      key: 'transform',
      render: (value: string) =>
        value === 'canonical' ? 'canonical（归一）' : 'passthrough（透传）'
    },
    {
      title: '能力覆盖',
      dataIndex: 'capabilities',
      key: 'capabilities',
      render: (value: string[]) =>
        value.length === 0
          ? '--'
          : value.map((item) => <Tag key={item}>{item}</Tag>)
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
    <div>
      <div className="admin-users-toolbar">
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={aliasId}
          placeholder="选择模型别名"
          aria-label="路由目标模型别名"
          style={{ width: 260 }}
          options={(aliasesQuery.data?.items ?? []).map((alias) => ({
            label: alias.owned_by
              ? `${alias.name}（${alias.owned_by}）`
              : alias.name,
            value: alias.id
          }))}
          onChange={(value) => setAliasId(value)}
        />
        <Button
          type="primary"
          disabled={!aliasId}
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建路由目标
        </Button>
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
      <Table<RouteTargetSummary>
        rowKey="id"
        columns={columns}
        dataSource={aliasId ? targetsQuery.data?.items ?? [] : []}
        loading={Boolean(aliasId) && targetsQuery.isFetching}
        locale={{ emptyText: aliasId ? '暂无路由目标' : '请选择模型别名' }}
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
    </div>
  );
}
