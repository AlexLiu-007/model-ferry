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
import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';
import { listChannels } from '../../api/channels';
import { listModelVersions } from '../../api/modelVersions';
import { listModelAliases } from '../../api/models';
import {
  createRouteTarget,
  deleteRouteTarget,
  listRouteTargets,
  listRouteTargetsGlobal,
  updateRouteTarget,
  type RouteTargetListItem,
  type RouteTargetSummary
} from '../../api/route-targets';
import { describeApiError, showApiError } from '../../app/feedback';
import { protocolLabel } from '../../utils/protocols';
import {
  RouteTargetFormDrawer,
  normalizeTargetsForRow,
  type RouteTargetFormRecord,
  type RouteTargetFormValues
} from '../models/RouteTargetFormDrawer';
import { DEFAULT_ENTRY_PROTOCOLS, PAGE_SIZE_OPTIONS } from '../models/constants';

const sameNormalizeTargets = (
  left: Record<string, string>,
  right: Record<string, string>
): boolean => {
  const leftKeys = Object.keys(left);
  const rightKeys = Object.keys(right);
  return (
    leftKeys.length === rightKeys.length &&
    leftKeys.every((key) => left[key] === right[key])
  );
};

const targetChanged = (
  original: RouteTargetSummary,
  next: {
    channel_id?: string;
    upstream_model: string;
    priority: number;
    weight: number;
    protocols: string[];
    normalize_targets: Record<string, string>;
  },
  entryProtocols: readonly string[]
): boolean =>
  original.channel_id !== next.channel_id ||
  original.upstream_model !== next.upstream_model ||
  original.priority !== next.priority ||
  original.weight !== next.weight ||
  original.protocols.length !== next.protocols.length ||
  original.protocols.some(
    (protocol, index) => protocol !== next.protocols[index]
  ) ||
  !sameNormalizeTargets(
    normalizeTargetsForRow(
      original.protocols,
      entryProtocols,
      original.normalize_targets
    ),
    next.normalize_targets
  );

export function RouteTargetsPage() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [searchParams, setSearchParams] = useSearchParams();
  const queryAliasId = searchParams.get('alias_id') ?? undefined;
  const [aliasId, setAliasId] = useState<string | undefined>(queryAliasId);
  const [versionId, setVersionId] = useState<string | undefined>(undefined);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<RouteTargetFormRecord | null>(null);
  const [editSession, setEditSession] = useState(0);

  useEffect(() => {
    setAliasId(queryAliasId);
    setVersionId(undefined);
    setPage(1);
  }, [queryAliasId]);

  const aliasesQuery = useQuery({
    queryKey: ['model-aliases', 'options'],
    queryFn: () => listModelAliases({ page: 1, pageSize: 100 })
  });

  const channelsQuery = useQuery({
    queryKey: ['channels', 'options'],
    queryFn: () => listChannels({ page: 1, pageSize: 100 })
  });

  const versionsQuery = useQuery({
    queryKey: ['model-versions', aliasId ?? ''],
    queryFn: () => listModelVersions(aliasId as string),
    enabled: Boolean(aliasId)
  });
  const versionOptions = (versionsQuery.data?.items ?? []).map((version) => ({
    label: `${version.version}（${version.status === 'active' ? '生效' : '停用'}）`,
    value: version.id
  }));
  const selectedAliasHasNoVersions =
    Boolean(aliasId) &&
    versionsQuery.isSuccess &&
    (versionsQuery.data?.items.length ?? 0) === 0;

  const targetsQuery = useQuery({
    queryKey: [
      'route-targets-global',
      aliasId,
      versionId,
      keyword,
      page,
      pageSize
    ],
    queryFn: () =>
      listRouteTargetsGlobal({
        aliasId,
        versionId,
        keyword: keyword || undefined,
        page,
        pageSize
      })
  });

  const editTargetsQuery = useQuery({
    queryKey: [
      'route-targets',
      'edit',
      editing?.alias_id ?? '',
      editing?.version_id ?? '',
      editSession
    ],
    queryFn: () =>
      listRouteTargets(
        editing?.alias_id as string,
        editing?.version_id
      ),
    enabled: formOpen && editing !== null
  });

  const saveMutation = useMutation({
    mutationFn: async ({
      record,
      values,
      initialTargets
    }: {
      record: RouteTargetFormRecord | null;
      values: RouteTargetFormValues;
      initialTargets: RouteTargetSummary[];
    }) => {
      if (record) {
        const aliasId = record.alias_id;
        const alias = aliasesQuery.data?.items.find(
          (item) => item.id === record.alias_id
        );
        const entryProtocols =
          alias && alias.entry_protocols.length > 0
            ? alias.entry_protocols
            : DEFAULT_ENTRY_PROTOCOLS;
        const initialById = new Map(
          initialTargets.map((target) => [target.id, target])
        );
        const keptIds = new Set(
          values.channels
            .map((row) => row.existing_id)
            .filter((id): id is string => Boolean(id))
        );
        for (const target of initialTargets) {
          if (!keptIds.has(target.id)) {
            await deleteRouteTarget(aliasId, target.id);
          }
        }
        for (const row of values.channels) {
          if (!row.existing_id) {
            continue;
          }
          const next = {
            channel_id: row.channel_id,
            upstream_model: row.upstream_model.trim(),
            priority: row.priority,
            weight: row.weight,
            protocols: row.protocols,
            normalize_targets: row.normalize_targets
          };
          const original = initialById.get(row.existing_id);
          if (original && !targetChanged(original, next, entryProtocols)) {
            continue;
          }
          await updateRouteTarget(aliasId, row.existing_id, next);
        }
        for (const row of values.channels) {
          if (row.existing_id) {
            continue;
          }
          await createRouteTarget(aliasId, {
            version_id: record.version_id,
            channel_id: row.channel_id as string,
            upstream_model: row.upstream_model.trim(),
            priority: row.priority,
            weight: row.weight,
            protocols: row.protocols,
            normalize_targets: row.normalize_targets
          });
        }
        return undefined;
      }
      for (const row of values.channels) {
        await createRouteTarget(values.alias_id, {
          version_id: values.version_id,
          channel_id: row.channel_id as string,
          upstream_model: row.upstream_model.trim(),
          priority: row.priority,
          weight: row.weight,
          protocols: row.protocols,
          normalize_targets: row.normalize_targets
        });
      }
      return undefined;
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (record: RouteTargetFormRecord) =>
      deleteRouteTarget(record.alias_id, record.id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({
      queryKey: ['route-targets-global']
    });
    await queryClient.invalidateQueries({ queryKey: ['route-targets'] });
    await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
    await queryClient.invalidateQueries({ queryKey: ['model-versions'] });
  };

  const handleSubmit = async (values: RouteTargetFormValues) => {
    if (editing && !editTargetsQuery.data) {
      return;
    }
    const initialTargets = editing ? (editTargetsQuery.data?.items ?? []) : [];
    try {
      await saveMutation.mutateAsync({
        record: editing,
        values,
        initialTargets
      });
      notification.success({
        message: editing ? '路由目标已更新' : '路由目标已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      await invalidate();
      showApiError(
        notification,
        error,
        editing ? '更新路由目标失败' : '创建路由目标失败'
      );
    }
  };

  const handleDelete = async (record: RouteTargetFormRecord) => {
    try {
      await deleteMutation.mutateAsync(record);
      notification.success({ message: '路由目标已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除路由目标失败');
    }
  };

  const columns: TableProps<RouteTargetListItem>['columns'] = [
    { title: '模型别名', dataIndex: 'alias_name', key: 'alias_name' },
    {
      title: '版本',
      key: 'version',
      render: (_, record) => (
        <Space size={4}>
          <span>{record.version || '—'}</span>
          {record.is_active_version ? (
            <Tag color="green">生效</Tag>
          ) : (
            <Tag>停用</Tag>
          )}
        </Space>
      )
    },
    {
      title: '渠道',
      dataIndex: 'channel_name',
      key: 'channel'
    },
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
    { title: '优先级', dataIndex: 'priority', key: 'priority' },
    { title: '权重', dataIndex: 'weight', key: 'weight' },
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
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => {
              setEditing(record);
              setEditSession((session) => session + 1);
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

  const aliasOptions = (aliasesQuery.data?.items ?? []).map((alias) => ({
    label: alias.owned_by ? `${alias.name}（${alias.owned_by}）` : alias.name,
    value: alias.id
  }));

  return (
    <PageContainer
      title="路由目标"
      subtitle="配置模型在各渠道的上游路由；按优先级升序尝试，失败自动 fallback 到下一路由；同一模型可配置多条路由；生效版本存在路由目标即视为已上架，租户可见"
    >
      <div className="admin-users-toolbar">
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={aliasId}
          placeholder="全部模型"
          aria-label="筛选模型别名"
          style={{ width: 260 }}
          options={aliasOptions}
          onChange={(value?: string) => {
            setAliasId(value);
            setVersionId(undefined);
            setPage(1);
            const next = new URLSearchParams(searchParams);
            if (value) {
              next.set('alias_id', value);
            } else {
              next.delete('alias_id');
            }
            setSearchParams(next, { replace: true });
          }}
        />
        {aliasId && (
          <Select
            allowClear
            value={versionId}
            placeholder="全部版本"
            aria-label="筛选版本"
            style={{ width: 200 }}
            loading={versionsQuery.isLoading}
            options={versionOptions}
            onChange={(value?: string) => {
              setVersionId(value);
              setPage(1);
            }}
          />
        )}
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索模型别名/渠道"
          aria-label="搜索路由目标"
          enterButton="搜索"
        />
        <Button
          type="primary"
          disabled={selectedAliasHasNoVersions}
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建路由目标
        </Button>
      </div>
      {selectedAliasHasNoVersions && (
        <Alert
          type="warning"
          showIcon
          style={{ marginBottom: 12 }}
          message="该模型暂无版本，请先在版本管理中创建版本"
        />
      )}
      {listError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<RouteTargetListItem>
        rowKey="id"
        columns={columns}
        dataSource={targetsQuery.data?.items ?? []}
        loading={targetsQuery.isFetching}
        locale={{ emptyText: '暂无路由目标' }}
        pagination={{
          current: page,
          pageSize,
          total: targetsQuery.data?.total ?? 0,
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
      <RouteTargetFormDrawer
        open={formOpen}
        record={editing}
        aliases={aliasesQuery.data?.items ?? []}
        defaultAliasId={aliasId}
        channels={channelsQuery.data?.items ?? []}
        editTargets={editing ? editTargetsQuery.data?.items : undefined}
        editLoading={editTargetsQuery.isLoading || editTargetsQuery.isFetching}
        editError={
          editTargetsQuery.isError
            ? describeApiError(
                editTargetsQuery.error,
                '加载路由目标失败'
              ).message
            : null
        }
        onRetryEdit={() => {
          void editTargetsQuery.refetch();
        }}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
