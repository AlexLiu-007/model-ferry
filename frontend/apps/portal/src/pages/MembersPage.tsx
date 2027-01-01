import {
  CopyOutlined,
  InfoCircleOutlined,
  LockOutlined,
  PlusOutlined
} from '@ant-design/icons';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Form,
  Input,
  Modal,
  Popconfirm,
  Result,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import { useState } from 'react';
import { PageContainer, copyText } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  createInviteRequest,
  listInvitesRequest,
  listMembersRequest,
  removeTenantMember,
  resetMemberPasswordRequest,
  revokeInviteRequest,
  type CreatedInvite,
  type InviteRecord,
  type InviteStatus,
  type TenantMemberRecord
} from '../api/invites';
import { describeApiError, showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';

const { Text } = Typography;

const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

const INVITE_STATUS_META: Record<
  InviteStatus,
  { label: string; color: string }
> = {
  pending: { label: '待接受', color: 'processing' },
  accepted: { label: '已接受', color: 'success' },
  revoked: { label: '已撤销', color: 'default' },
  expired: { label: '已过期', color: 'warning' }
};

const INVITE_STATUS_OPTIONS = (
  Object.keys(INVITE_STATUS_META) as InviteStatus[]
).map((value) => ({ label: INVITE_STATUS_META[value].label, value }));

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
};

const formatTime = (value: string | null | undefined): string =>
  formatDateTimeShanghai(value, '--');

interface InviteFormValues {
  email: string;
}

function InviteModal({
  open,
  onClose
}: {
  open: boolean;
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<InviteFormValues>();
  const [created, setCreated] = useState<CreatedInvite | null>(null);

  const createMutation = useMutation({
    mutationFn: (email: string) => createInviteRequest({ email })
  });

  const handleClose = () => {
    setCreated(null);
    form.resetFields();
    onClose();
  };

  const handleSubmit = async (values: InviteFormValues) => {
    try {
      const result = await createMutation.mutateAsync(values.email.trim());
      setCreated(result);
      await queryClient.invalidateQueries({ queryKey: ['portal-invites'] });
    } catch (error) {
      showApiError(notification, error, '生成邀请链接失败');
    }
  };

  const handleCopy = async () => {
    if (!created) {
      return;
    }
    const result = await copyText(created.url);
    if (!result.ok) {
      notification.error({
        message: '复制失败，请手动复制邀请链接',
        description: `${result.error ?? '剪贴板不可用'}；请手动选中输入框中的邀请链接并复制。`
      });
      return;
    }
    notification.success({ message: '邀请链接已复制' });
  };

  return (
    <Modal
      open={open}
      title={created ? '邀请链接已生成' : '邀请成员'}
      okText={created ? '完成' : '生成邀请链接'}
      cancelText="取消"
      confirmLoading={createMutation.isPending}
      onOk={() => {
        if (created) {
          handleClose();
        } else {
          form.submit();
        }
      }}
      onCancel={handleClose}
      destroyOnHidden
    >
      {created ? (
        <Space direction="vertical" size="middle" style={{ width: '100%' }}>
          <Alert
            type="success"
            showIcon
            message={`已为 ${created.email} 生成一次性邀请链接`}
          />
          <Space.Compact style={{ width: '100%' }}>
            <Input readOnly value={created.url} aria-label="邀请链接" />
            <Button
              icon={<CopyOutlined aria-hidden="true" />}
              onClick={() => void handleCopy()}
            >
              复制
            </Button>
          </Space.Compact>
          <Text type="secondary">
            过期时间：{formatTime(created.expires_at)}（仅可使用一次）
          </Text>
        </Space>
      ) : (
        <Form<InviteFormValues>
          form={form}
          layout="vertical"
          requiredMark={false}
          preserve={false}
          onFinish={handleSubmit}
        >
          <Form.Item
            label="成员邮箱"
            name="email"
            rules={[
              { required: true, message: '请输入成员邮箱' },
              { pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' },
              { max: 254, message: '邮箱不能超过 254 个字符' }
            ]}
            extra="仅支持尚未注册的邮箱，邀请链接默认 7 天内有效。"
          >
            <Input
              maxLength={254}
              autoComplete="off"
              placeholder="new@example.com"
              aria-label="成员邮箱"
            />
          </Form.Item>
        </Form>
      )}
    </Modal>
  );
}

export function MembersPage() {
  const { notification, message } = App.useApp();
  const { user } = useAuth();
  const queryClient = useQueryClient();
  const [inviteOpen, setInviteOpen] = useState(false);

  const [memberPage, setMemberPage] = useState(1);
  const [memberPageSize, setMemberPageSize] = useState(10);
  const [memberSearchText, setMemberSearchText] = useState('');
  const [memberKeyword, setMemberKeyword] = useState('');

  const [invitePage, setInvitePage] = useState(1);
  const [invitePageSize, setInvitePageSize] = useState(10);
  const [inviteStatus, setInviteStatus] = useState<InviteStatus | undefined>(
    undefined
  );

  const isOwner = user?.role === 'owner';

  const membersQuery = useQuery({
    queryKey: ['portal-members', memberPage, memberPageSize, memberKeyword],
    queryFn: () =>
      listMembersRequest({
        page: memberPage,
        pageSize: memberPageSize,
        keyword: memberKeyword
      }),
    enabled: isOwner
  });

  const invitesQuery = useQuery({
    queryKey: ['portal-invites', invitePage, invitePageSize, inviteStatus],
    queryFn: () =>
      listInvitesRequest({
        page: invitePage,
        pageSize: invitePageSize,
        status: inviteStatus
      }),
    enabled: isOwner
  });

  const revokeMutation = useMutation({
    mutationFn: (id: string) => revokeInviteRequest(id)
  });

  const removeMemberMutation = useMutation({
    mutationFn: (id: string) => removeTenantMember(id)
  });
  const resetPasswordMutation = useMutation({
    mutationFn: (id: string) => resetMemberPasswordRequest(id)
  });

  if (!user) {
    return null;
  }

  if (!isOwner) {
    return (
      <Result
        status="403"
        title="无权限"
        subTitle="仅租户管理员可访问成员管理"
      />
    );
  }

  const handleRevoke = async (record: InviteRecord) => {
    try {
      await revokeMutation.mutateAsync(record.id);
      notification.success({ message: '邀请已撤销' });
      await queryClient.invalidateQueries({ queryKey: ['portal-invites'] });
    } catch (error) {
      showApiError(notification, error, '撤销邀请失败');
    }
  };

  const handleResetPassword = async (record: TenantMemberRecord) => {
    try {
      await resetPasswordMutation.mutateAsync(record.id);
      notification.success({
        message: '临时密码已发送',
        description: `已发送至 ${record.email}，请使用临时密码登录后立即修改密码。`
      });
    } catch (error) {
      showApiError(notification, error, '重置密码失败');
    }
  };

  const handleRemoveMember = async (record: TenantMemberRecord) => {
    try {
      await removeMemberMutation.mutateAsync(record.id);
      message.success('成员已移除');
      await queryClient.invalidateQueries({ queryKey: ['portal-members'] });
    } catch (error) {
      message.error(describeApiError(error, '移除成员失败').message);
    }
  };

  const memberColumns: TableProps<TenantMemberRecord>['columns'] = [
    { title: '邮箱', dataIndex: 'email', key: 'email' },
    { title: '显示名称', dataIndex: 'display_name', key: 'display_name' },
    {
      title: '角色',
      dataIndex: 'role',
      key: 'role',
      render: (value: string) => (
        <Tag color={value === 'owner' ? 'blue' : 'default'}>
          {ROLE_LABELS[value] ?? value}
        </Tag>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: string) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {value === 'active' ? '启用' : '停用'}
        </Tag>
      )
    },
    {
      title: '禁用原因',
      dataIndex: 'disabled_reason',
      key: 'disabled_reason',
      render: (value: TenantMemberRecord['disabled_reason']) => {
        if (value === 'manual') {
          return <Tag>手动禁用</Tag>;
        }
        if (value === 'tenant_disabled') {
          return <Tag color="orange">租户禁用连带</Tag>;
        }
        return '—';
      }
    },
    {
      title: '注册时间',
      dataIndex: 'registered_at',
      key: 'registered_at',
      render: (value: string) => formatTime(value)
    },
    {
      title: '最近登录',
      dataIndex: 'last_login_at',
      key: 'last_login_at',
      render: (value: string | null) => formatTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) =>
        record.role === 'member' ? (
          <Space size="small">
            <Popconfirm
              title={`确认重置成员「${record.display_name}」的密码？`}
              description={`将生成临时密码并发送至 ${record.email}，该成员登录后需立即修改密码。`}
              okText="确认重置"
              cancelText="取消"
              onConfirm={() => handleResetPassword(record)}
            >
              <Button
                type="link"
                size="small"
                icon={<LockOutlined aria-hidden="true" />}
                loading={
                  resetPasswordMutation.isPending &&
                  resetPasswordMutation.variables === record.id
                }
              >
                重置密码
              </Button>
            </Popconfirm>
            <Popconfirm
              title={`确认移除成员「${record.display_name}」？`}
              description="移除后该成员将无法登录，历史数据保留。"
              okText="移除"
              cancelText="取消"
              okButtonProps={{ danger: true }}
              onConfirm={() => handleRemoveMember(record)}
            >
              <Button
                type="link"
                size="small"
                danger
                loading={
                  removeMemberMutation.isPending &&
                  removeMemberMutation.variables === record.id
                }
              >
                移除
              </Button>
            </Popconfirm>
          </Space>
        ) : (
          '--'
        )
    }
  ];

  const inviteColumns: TableProps<InviteRecord>['columns'] = [
    { title: '邮箱', dataIndex: 'email', key: 'email' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: InviteStatus) => {
        const meta = INVITE_STATUS_META[value];
        return <Tag color={meta?.color}>{meta?.label ?? value}</Tag>;
      }
    },
    {
      title: '过期时间',
      dataIndex: 'expires_at',
      key: 'expires_at',
      render: (value: string) => formatTime(value)
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) => formatTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) =>
        record.status === 'pending' || record.status === 'expired' ? (
          <Popconfirm
            title="确认撤销该邀请？"
            description="撤销后邀请链接将立即失效"
            okText="撤销"
            cancelText="取消"
            okButtonProps={{ danger: true }}
            onConfirm={() => handleRevoke(record)}
          >
            <Button type="link" size="small" danger>
              撤销
            </Button>
          </Popconfirm>
        ) : (
          '--'
        )
    }
  ];

  const membersError = membersQuery.isError
    ? describeApiError(membersQuery.error, '加载成员列表失败')
    : null;
  const invitesError = invitesQuery.isError
    ? describeApiError(invitesQuery.error, '加载邀请记录失败')
    : null;

  const applyMemberSearch = (value: string) => {
    const nextKeyword = value.trim();
    if (nextKeyword === memberKeyword && memberPage === 1) {
      void membersQuery.refetch();
      return;
    }
    setMemberKeyword(nextKeyword);
    setMemberPage(1);
  };

  return (
    <PageContainer
      title="成员管理"
      subtitle="邀请成员加入租户并查看邀请记录"
      extra={
        <Button
          type="primary"
          icon={<PlusOutlined aria-hidden="true" />}
          onClick={() => setInviteOpen(true)}
        >
          邀请成员
        </Button>
      }
    >
      <Card title="租户成员" className="portal-card">
        <div className="portal-scope-note">
          <InfoCircleOutlined aria-hidden="true" />
          <Typography.Text type="secondary">
            邀请成员加入租户后，成员可创建并管理自己的 API Key；管理员可统一查看与治理。
          </Typography.Text>
        </div>
        <div className="portal-filter-bar" role="search" aria-label="成员筛选">
          <div className="portal-filter-field portal-filter-field--grow">
            <span className="portal-filter-label">搜索成员</span>
            <Input.Search
              allowClear
              value={memberSearchText}
              onChange={(event) => setMemberSearchText(event.target.value)}
              onSearch={applyMemberSearch}
              placeholder="搜索邮箱或显示名称"
              aria-label="搜索成员"
              enterButton="搜索"
              style={{ width: '100%' }}
            />
          </div>
          <span className="portal-filter-count">
            共 {membersQuery.data?.total ?? 0} 位成员
          </span>
        </div>
        {membersError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={membersError.message}
            description={membersError.description}
          />
        )}
        <Table<TenantMemberRecord>
          rowKey="id"
          columns={memberColumns}
          dataSource={membersQuery.data?.items ?? []}
          loading={membersQuery.isFetching}
          locale={{ emptyText: '暂无成员' }}
          pagination={{
            current: memberPage,
            pageSize: memberPageSize,
            total: membersQuery.data?.total ?? 0,
            showSizeChanger: true,
            pageSizeOptions: PAGE_SIZE_OPTIONS,
            showTotal: (total) => `共 ${total} 条`,
            onChange: (nextPage, nextPageSize) => {
              if (nextPageSize !== memberPageSize) {
                setMemberPageSize(nextPageSize);
                setMemberPage(1);
              } else {
                setMemberPage(nextPage);
              }
            }
          }}
        />
      </Card>
      <Card title="邀请记录" className="portal-card">
        <div className="portal-filter-bar" role="search" aria-label="邀请记录筛选">
          <div className="portal-filter-field portal-filter-field--compact">
            <span className="portal-filter-label">邀请状态</span>
            <Select
              allowClear
              value={inviteStatus}
              placeholder="全部状态"
              aria-label="筛选邀请状态"
              options={INVITE_STATUS_OPTIONS}
              style={{ width: 160 }}
              onChange={(value) => {
                setInviteStatus(value);
                setInvitePage(1);
              }}
            />
          </div>
          <span className="portal-filter-count">
            共 {invitesQuery.data?.total ?? 0} 条邀请记录
          </span>
        </div>
        {invitesError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={invitesError.message}
            description={invitesError.description}
          />
        )}
        <Table<InviteRecord>
          rowKey="id"
          columns={inviteColumns}
          dataSource={invitesQuery.data?.items ?? []}
          loading={invitesQuery.isFetching}
          locale={{ emptyText: '暂无邀请记录' }}
          pagination={{
            current: invitePage,
            pageSize: invitePageSize,
            total: invitesQuery.data?.total ?? 0,
            showSizeChanger: true,
            pageSizeOptions: PAGE_SIZE_OPTIONS,
            showTotal: (total) => `共 ${total} 条`,
            onChange: (nextPage, nextPageSize) => {
              if (nextPageSize !== invitePageSize) {
                setInvitePageSize(nextPageSize);
                setInvitePage(1);
              } else {
                setInvitePage(nextPage);
              }
            }
          }}
        />
      </Card>
      <InviteModal open={inviteOpen} onClose={() => setInviteOpen(false)} />
    </PageContainer>
  );
}
