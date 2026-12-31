import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Descriptions,
  Input,
  Modal,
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
  updateChannelCostDiscount,
  type ChannelStatus,
  type ChannelSummary,
  type ChannelTestResponse,
  type ChannelTestStatus
} from '../../api/channels';
import { usePermissions } from '../../auth/usePermissions';
import { describeApiError, showApiError } from '../../app/feedback';
import { ChannelAuthConfigModal } from './ChannelAuthConfigModal';
import {
  ChannelCostDiscountModal,
  type ChannelCostDiscountFormValues
} from './ChannelCostDiscountModal';
import { ChannelFormModal, type ChannelFormValues } from './ChannelFormModal';
import { ChannelKeysDrawer } from './ChannelKeysDrawer';
import { protocolLabel } from '../../utils/protocols';
import { formatMultiplier } from '../models/constants';
import {
  PAGE_SIZE_OPTIONS,
  rowsToProtocolBaseUrls,
  STATUS_OPTIONS,
  toAuthConfig,
  type AuthConfigFormValues
} from './constants';

const CHANNEL_TEST_STATUS_META: Record<
  ChannelTestStatus,
  { label: string; color: string }
> = {
  ok: { label: '连接正常', color: 'green' },
  auth_failed: { label: '认证失败', color: 'red' },
  unreachable: { label: '无法连通', color: 'orange' },
  no_key: { label: '未配置密钥', color: 'default' }
};

export function ChannelsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManageChannel = can('channel:manage');
  const canManageCost = can('channel:cost_manage');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ChannelStatus | undefined>(undefined);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ChannelSummary | null>(null);
  const [authConfigChannel, setAuthConfigChannel] =
    useState<ChannelSummary | null>(null);
  const [viewingKeys, setViewingKeys] = useState<ChannelSummary | null>(null);
  const [editingCostChannel, setEditingCostChannel] =
    useState<ChannelSummary | null>(null);
  const [testingChannelId, setTestingChannelId] = useState<string | null>(
    null
  );
  const [testResult, setTestResult] = useState<{
    channel: ChannelSummary;
    result: ChannelTestResponse;
  } | null>(null);

  const listQuery = useQuery({
    queryKey: ['channels', page, pageSize, keyword, status],
    queryFn: () =>
      listChannels({
        page,
        pageSize,
        keyword,
        status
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
        name: values.name.trim(),
        base_url: values.base_url.trim(),
        protocol_base_urls: rowsToProtocolBaseUrls(values.protocol_base_urls),
        ...(canManageCost
          ? { cost_discount_bp: Math.round(values.cost_discount * 10000) }
          : {}),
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
  const costMutation = useMutation({
    mutationFn: ({
      channelId,
      costDiscountBp
    }: {
      channelId: string;
      costDiscountBp: number;
    }) => updateChannelCostDiscount(channelId, costDiscountBp)
  });
  const testMutation = useMutation({
    mutationFn: (channelId: string) => testChannel(channelId)
  });

  const handleTest = async (record: ChannelSummary) => {
    setTestingChannelId(record.id);
    try {
      const result = await testMutation.mutateAsync(record.id);
      setTestResult({ channel: record, result });
    } catch (error) {
      showApiError(notification, error, '渠道连通性测试失败');
    } finally {
      setTestingChannelId(null);
    }
  };

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['channels'] });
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

  const handleCostSubmit = async (values: ChannelCostDiscountFormValues) => {
    if (!editingCostChannel) {
      return;
    }
    try {
      await costMutation.mutateAsync({
        channelId: editingCostChannel.id,
        costDiscountBp: Math.round(values.cost_discount * 10000)
      });
      notification.success({ message: '渠道成本折扣已更新' });
      setEditingCostChannel(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '更新渠道成本折扣失败');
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

  const columns: TableProps<ChannelSummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name', width: 110 },
    {
      title: 'Base URL',
      dataIndex: 'base_url',
      key: 'base_url',
      width: 190,
      ellipsis: true,
      render: (value: string) => (
        <span className="channel-url-ellipsis" title={value}>
          {value}
        </span>
      )
    },
    {
      title: '协议 Base URL',
      dataIndex: 'protocol_base_urls',
      key: 'protocol_base_urls',
      width: 300,
      render: (value: Record<string, string> | undefined) => {
        const entries = Object.entries(value ?? {});
        if (entries.length === 0) {
          return '--';
        }
        return (
          <div className="channel-protocol-url-list">
            {entries.map(([code, url]) => (
              <div className="channel-protocol-url-row" key={code}>
                <Tag className="channel-protocol-tag" title={code}>
                  {protocolLabel(code)}
                </Tag>
                <span className="channel-url-ellipsis" title={url}>
                  {url}
                </span>
              </div>
            ))}
          </div>
        );
      }
    },
    {
      title: '成本折扣',
      dataIndex: 'cost_discount_bp',
      key: 'cost_discount_bp',
      width: 86,
      render: (value: number | undefined) => formatMultiplier(value ?? 10000)
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      width: 72,
      render: (value: ChannelStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {value === 'active' ? '启用' : '停用'}
        </Tag>
      )
    },
    { title: '密钥数', dataIndex: 'key_count', key: 'key_count', width: 66 },
    ...(canManageChannel || canManageCost
      ? [
          {
            title: '操作',
            key: 'actions',
            width: 290,
            fixed: 'right' as const,
            render: (_: unknown, record: ChannelSummary) => (
              <Space size="small" className="channel-actions">
                {canManageChannel && (
                  <>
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
                      loading={testingChannelId === record.id}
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
                  </>
                )}
                {canManageCost && !canManageChannel && (
                  <Button
                    type="link"
                    size="small"
                    onClick={() => setEditingCostChannel(record)}
                  >
                    设置成本折扣
                  </Button>
                )}
                {canManageChannel && (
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
                )}
              </Space>
            )
          }
        ]
      : [])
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
          placeholder="搜索名称或 Base URL"
          aria-label="搜索渠道"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选渠道状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setKeyword(searchText.trim());
            setPage(1);
          }}
        />
        {canManageChannel && (
          <Button
            type="primary"
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            新建渠道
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
      <Table<ChannelSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无渠道' }}
        scroll={{ x: 1030 }}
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
        submitting={saveMutation.isPending}
        canManageCostDiscount={canManageCost}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      <ChannelCostDiscountModal
        channel={editingCostChannel}
        submitting={costMutation.isPending}
        onCancel={() => setEditingCostChannel(null)}
        onSubmit={handleCostSubmit}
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
      <Modal
        open={testResult !== null}
        title={
          testResult ? `连通性测试 · ${testResult.channel.name}` : '连通性测试'
        }
        footer={[
          <Button
            key="close"
            type="primary"
            onClick={() => setTestResult(null)}
          >
            关闭
          </Button>
        ]}
        onCancel={() => setTestResult(null)}
        destroyOnHidden
      >
        {testResult && (
          <Descriptions column={1} bordered size="small">
            <Descriptions.Item label="状态">
              <Tag color={CHANNEL_TEST_STATUS_META[testResult.result.status]?.color}>
                {CHANNEL_TEST_STATUS_META[testResult.result.status]?.label ??
                  testResult.result.status}
              </Tag>
            </Descriptions.Item>
            <Descriptions.Item label="HTTP 状态码">
              {testResult.result.http_status ?? '—'}
            </Descriptions.Item>
            <Descriptions.Item label="耗时">
              {testResult.result.latency_ms} ms
            </Descriptions.Item>
            <Descriptions.Item label="消息">
              {testResult.result.message || '—'}
            </Descriptions.Item>
          </Descriptions>
        )}
      </Modal>
    </div>
  );
}
