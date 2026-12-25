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
import { useState } from 'react';
import {
  createChannel,
  deleteChannel,
  listChannels,
  testChannel,
  updateChannel,
  type ChannelStatus,
  type ChannelSummary
} from '../../api/channels';
import { listProviders, type ProviderSummary } from '../../api/providers';
import { describeApiError, showApiError } from '../../app/feedback';
import { ChannelAuthConfigModal } from './ChannelAuthConfigModal';
import { ChannelFormModal, type ChannelFormValues } from './ChannelFormModal';
import { ChannelKeysDrawer } from './ChannelKeysDrawer';
import {
  PAGE_SIZE_OPTIONS,
  STATUS_OPTIONS,
  toAuthConfig,
  type AuthConfigFormValues
} from './constants';

export function ChannelsTab() {
  const { message, notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ChannelStatus | undefined>(undefined);
  const [providerFilter, setProviderFilter] = useState<string | undefined>(
    undefined
  );
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ChannelSummary | null>(null);
  const [authConfigChannel, setAuthConfigChannel] =
    useState<ChannelSummary | null>(null);
  const [viewingKeys, setViewingKeys] = useState<ChannelSummary | null>(null);

  const providersQuery = useQuery({
    queryKey: ['providers', 'options'],
    queryFn: () => listProviders({ page: 1, pageSize: 100 })
  });

  const listQuery = useQuery({
    queryKey: [
      'channels',
      page,
      pageSize,
      keyword,
      status,
      providerFilter
    ],
    queryFn: () =>
      listChannels({
        page,
        pageSize,
        keyword,
        status,
        providerId: providerFilter
      })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ChannelSummary | null;
      values: ChannelFormValues;
    }) => {
      const input = {
        provider_id: values.provider_id,
        name: values.name.trim(),
        base_url: values.base_url.trim(),
        weight: values.weight,
        status: values.status,
        remark: (values.remark ?? '').trim()
      };
      if (record) {
        return updateChannel(record.id, input);
      }
      const initialSecret = values.initial_secret ?? '';
      return createChannel({
        ...input,
        ...(initialSecret ? { initial_secret: initialSecret } : {})
      });
    }
  });

  const authConfigMutation = useMutation({
    mutationFn: ({
      channelId,
      authConfig
    }: {
      channelId: string;
      authConfig: ChannelSummary['auth_config'];
    }) => updateChannel(channelId, { auth_config: authConfig })
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteChannel(id)
  });

  const testMutation = useMutation({
    mutationFn: (channel: ChannelSummary) => testChannel(channel.id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['channels'] });
    await queryClient.invalidateQueries({ queryKey: ['providers'] });
  };

  const handleSubmit = async (values: ChannelFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '渠道已更新' : '渠道已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, editing ? '更新渠道失败' : '创建渠道失败');
    }
  };

  const handleAuthConfigSubmit = async (values: AuthConfigFormValues) => {
    if (!authConfigChannel) {
      return;
    }
    try {
      await authConfigMutation.mutateAsync({
        channelId: authConfigChannel.id,
        authConfig: toAuthConfig(values)
      });
      notification.success({ message: '认证配置已更新' });
      setAuthConfigChannel(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '更新认证配置失败');
    }
  };

  const handleDelete = async (record: ChannelSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '渠道已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除渠道失败');
    }
  };

  const handleTest = async (record: ChannelSummary) => {
    try {
      const result = await testMutation.mutateAsync(record);
      message.info(result.message);
    } catch (error) {
      showApiError(notification, error, '连通性测试失败');
    }
  };

  const providerOptions = (providersQuery.data?.items ?? []).map(
    (provider: ProviderSummary) => ({
      label: `${provider.name}（${provider.code}）`,
      value: provider.id
    })
  );

  const columns: TableProps<ChannelSummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      render: (value: string, record) => `${value}（${record.provider_code}）`
    },
    { title: 'Base URL', dataIndex: 'base_url', key: 'base_url' },
    { title: '权重', dataIndex: 'weight', key: 'weight' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ChannelStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {value === 'active' ? '启用' : '停用'}
        </Tag>
      )
    },
    { title: '密钥数', dataIndex: 'key_count', key: 'key_count' },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => setViewingKeys(record)}
          >
            {record.key_count === 0 ? '配置密钥' : '密钥池'}
          </Button>
          <Button
            type="link"
            size="small"
            onClick={() => setAuthConfigChannel(record)}
          >
            认证配置
          </Button>
          <Button
            type="link"
            size="small"
            loading={
              testMutation.isPending &&
              testMutation.variables?.id === record.id
            }
            onClick={() => void handleTest(record)}
          >
            连通性测试
          </Button>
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
            title="确认删除该渠道？"
            description="渠道下存在密钥时无法删除"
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

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载渠道列表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索名称、Base URL 或供应商"
          aria-label="搜索渠道"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={providerFilter}
          placeholder="供应商"
          aria-label="筛选供应商"
          style={{ width: 200 }}
          options={providerOptions}
          onChange={(value) => {
            setProviderFilter(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选渠道状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
        <Button
          type="primary"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建渠道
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
      <Table<ChannelSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无渠道' }}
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
      <ChannelFormModal
        open={formOpen}
        record={editing}
        providers={providersQuery.data?.items ?? []}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      <ChannelAuthConfigModal
        open={authConfigChannel !== null}
        record={authConfigChannel}
        submitting={authConfigMutation.isPending}
        onCancel={() => setAuthConfigChannel(null)}
        onSubmit={handleAuthConfigSubmit}
      />
      <ChannelKeysDrawer
        channel={viewingKeys}
        onClose={() => setViewingKeys(null)}
      />
    </div>
  );
}
