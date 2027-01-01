import {
  CopyOutlined,
  InfoCircleOutlined,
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
  Select,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
  type TableProps
} from 'antd';
import { useEffect, useState } from 'react';
import { fetchAllPages } from '@model-ferry/shared-http';
import {
  PageContainer,
  copyText,
  useCopyToClipboard
} from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  listMembersRequest,
  type TenantMemberRecord
} from '../api/invites';
import {
  approveKey,
  createKey,
  deleteKey,
  getKeyQuota,
  getKeySecret,
  listKeys,
  rejectKey,
  setKeyQuota,
  updateKey,
  type CreatedKey,
  type KeyApprovalStatus,
  type KeyQuota,
  type KeyStatus,
  type KeySummary
} from '../api/keys';
import { listPortalModels } from '../api/models';
import { describeApiError, showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';

const { Text } = Typography;

const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

const MAX_VISIBLE_MODELS = 2;

const STATUS_META: Record<KeyStatus, { label: string; color: string }> = {
  active: { label: '启用', color: 'green' },
  disabled: { label: '停用', color: 'default' }
};

const APPROVAL_META: Record<KeyApprovalStatus, { label: string; color: string }> =
  {
    pending: { label: '待审批', color: 'orange' },
    approved: { label: '已通过', color: 'success' },
    rejected: { label: '已拒绝', color: 'error' }
  };

const STATUS_OPTIONS = (
  Object.keys(STATUS_META) as KeyStatus[]
).map((value) => ({ label: STATUS_META[value].label, value }));

const formatTime = (value: string | null | undefined): string =>
  formatDateTimeShanghai(value, '—');

const ellipsisText = (value: string) => (
  <span className="keys-table__ellipsis" title={value}>
    {value}
  </span>
);

const memberOptions = (members: TenantMemberRecord[]) =>
  members.map((member) => ({
    label: `${member.display_name}（${member.email}）`,
    value: member.id
  }));

const RPM_LIMIT_MAX = 1_000_000;
const TPM_LIMIT_MAX = 1_000_000_000;

const parseRateLimit = (text: string | undefined, max: number): number | null => {
  const trimmed = (text ?? '').trim();
  if (!/^\d+$/.test(trimmed)) {
    return null;
  }
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value <= 0 || value > max) {
    return null;
  }
  return value;
};

const createRateLimitValidator =
  (label: string, max: number) =>
  (_rule: unknown, value: string | undefined): Promise<void> => {
    const trimmed = (value ?? '').trim();
    if (trimmed === '' || parseRateLimit(trimmed, max) !== null) {
      return Promise.resolve();
    }
    return Promise.reject(
      new Error(`${label} 限额必须为 1~${max} 的正整数`)
    );
  };

const parseRateLimitInput = (
  text: string | undefined,
  max: number
): number | null | undefined => {
  const trimmed = (text ?? '').trim();
  if (trimmed === '') {
    return null;
  }
  return parseRateLimit(trimmed, max) ?? undefined;
};

interface CreateKeyFormValues {
  name: string;
  assigned_user_id?: string;
  allowed_models?: string[];
  rpm_limit_input?: string;
  tpm_limit_input?: string;
}

function CreateKeyModal({
  open,
  isOwner,
  members,
  onClose
}: {
  open: boolean;
  isOwner: boolean;
  members: TenantMemberRecord[];
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<CreateKeyFormValues>();
  const [created, setCreated] = useState<CreatedKey | null>(null);
  const [copied, setCopied] = useState(false);

  const modelsQuery = useQuery({
    queryKey: ['portal-models'],
    queryFn: () => listPortalModels(),
    enabled: open
  });

  const createMutation = useMutation({ mutationFn: createKey });

  const handleClose = () => {
    setCreated(null);
    setCopied(false);
    form.resetFields();
    onClose();
  };

  const handleSubmit = async (values: CreateKeyFormValues) => {
    try {
      const rpmLimit = parseRateLimitInput(
        values.rpm_limit_input,
        RPM_LIMIT_MAX
      );
      const tpmLimit = parseRateLimitInput(
        values.tpm_limit_input,
        TPM_LIMIT_MAX
      );
      if (rpmLimit === undefined || tpmLimit === undefined) {
        return;
      }
      const result = await createMutation.mutateAsync({
        name: values.name.trim(),
        allowed_models: values.allowed_models ?? [],
        ...(isOwner && values.assigned_user_id
          ? { assigned_user_id: values.assigned_user_id }
          : {}),
        ...(isOwner && rpmLimit !== null ? { rpm_limit: rpmLimit } : {}),
        ...(isOwner && tpmLimit !== null ? { tpm_limit: tpmLimit } : {})
      });
      setCreated(result);
      setCopied(false);
      await queryClient.invalidateQueries({ queryKey: ['portal-keys'] });
    } catch (error) {
      showApiError(notification, error, '创建 API Key 失败');
    }
  };

  const handleCopy = async () => {
    if (!created) {
      return;
    }
    const result = await copyText(created.key);
    if (!result.ok) {
      notification.error({
        message: '复制失败，请手动复制',
        description: `${result.error ?? '剪贴板不可用'}；请手动选中上方密钥并复制。`
      });
      return;
    }
    setCopied(true);
    notification.success({ message: '密钥已复制' });
  };

  return (
    <Modal
      open={open}
      title={created ? 'API Key 已创建' : '创建 API Key'}
      okText={created ? '完成' : '创建'}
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
          {created.approval_status === 'pending' && (
            <Alert
              type="info"
              showIcon
              message="已提交租户管理员审批，审批通过后方可使用"
            />
          )}
          <Alert
            type="warning"
            showIcon
            message="请妥善保存；后续可在列表复制完整 Key，请勿泄露"
          />
          <Space.Compact style={{ width: '100%' }}>
            <Input
              readOnly
              value={created.key}
              aria-label="API Key"
              style={{ fontFamily: 'monospace' }}
            />
            <Button
              icon={<CopyOutlined aria-hidden="true" />}
              onClick={() => void handleCopy()}
            >
              {copied ? '已复制' : '复制'}
            </Button>
          </Space.Compact>
        </Space>
      ) : (
        <Form<CreateKeyFormValues>
          form={form}
          layout="vertical"
          requiredMark={false}
          preserve={false}
          onFinish={handleSubmit}
        >
          <Form.Item
            label="名称"
            name="name"
            rules={[
              { required: true, whitespace: true, message: '请输入 Key 名称' },
              { max: 64, message: '名称不能超过 64 个字符' }
            ]}
          >
            <Input
              maxLength={64}
              autoComplete="off"
              placeholder="例如 prod-gateway"
              aria-label="Key 名称"
            />
          </Form.Item>
          <Form.Item
            label="可访问模型"
            name="allowed_models"
            extra="至少选择 1 个模型；未选择任何模型时无法创建 Key"
            rules={[
              {
                validator: (_rule: unknown, value: string[] | undefined) =>
                  Array.isArray(value) && value.length > 0
                    ? Promise.resolve()
                    : Promise.reject(new Error('请至少选择一个可访问模型'))
              }
            ]}
          >
            <Select
              mode="multiple"
              allowClear
              showSearch
              optionFilterProp="label"
              placeholder="请选择至少一个模型"
              aria-label="可访问模型"
              options={(modelsQuery.data?.items ?? []).map((model) => ({
                label: model.name,
                value: model.name
              }))}
            />
          </Form.Item>
          {isOwner && (
            <>
              <Form.Item label="分配给成员（可选）" name="assigned_user_id">
                <Select
                  allowClear
                  placeholder="不分配"
                  aria-label="分配给成员"
                  options={memberOptions(members)}
                />
              </Form.Item>
              <Form.Item
                label="RPM 限额（次/分钟，可选）"
                name="rpm_limit_input"
                rules={[
                  {
                    validator: createRateLimitValidator('RPM', RPM_LIMIT_MAX)
                  }
                ]}
              >
                <Input
                  autoComplete="off"
                  placeholder="不填表示不限额"
                  aria-label="RPM 限额（次/分钟，可选）"
                />
              </Form.Item>
              <Form.Item
                label="TPM 限额（Token/分钟，可选）"
                name="tpm_limit_input"
                rules={[
                  {
                    validator: createRateLimitValidator('TPM', TPM_LIMIT_MAX)
                  }
                ]}
              >
                <Input
                  autoComplete="off"
                  placeholder="不填表示不限额"
                  aria-label="TPM 限额（Token/分钟，可选）"
                />
              </Form.Item>
            </>
          )}
        </Form>
      )}
    </Modal>
  );
}

function AssignKeyModal({
  record,
  members,
  onClose
}: {
  record: KeySummary | null;
  members: TenantMemberRecord[];
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [assignee, setAssignee] = useState<string | undefined>(
    record?.assigned_user_id ?? undefined
  );

  const assignMutation = useMutation({
    mutationFn: (input: { id: string; assigned_user_id: string | null }) =>
      updateKey(input.id, { assigned_user_id: input.assigned_user_id })
  });

  const handleSubmit = async () => {
    if (!record) {
      return;
    }
    try {
      await assignMutation.mutateAsync({
        id: record.id,
        assigned_user_id: assignee ?? null
      });
      notification.success({
        message: assignee ? '已分配 Key' : '已取消分配'
      });
      await queryClient.invalidateQueries({ queryKey: ['portal-keys'] });
      onClose();
    } catch (error) {
      showApiError(notification, error, '更新分配失败');
    }
  };

  return (
    <Modal
      open={record !== null}
      title={record ? `分配 API Key · ${record.name}` : '分配 API Key'}
      okText="保存"
      cancelText="取消"
      confirmLoading={assignMutation.isPending}
      onOk={() => void handleSubmit()}
      onCancel={onClose}
      destroyOnHidden
    >
      <Space direction="vertical" size="small" style={{ width: '100%' }}>
        <Text type="secondary">清空选择即取消分配。</Text>
        <Select
          allowClear
          style={{ width: '100%' }}
          placeholder="不分配"
          aria-label="分配给成员"
          value={assignee}
          options={memberOptions(members)}
          onChange={(value) => setAssignee(value ?? undefined)}
        />
      </Space>
    </Modal>
  );
}

interface EditKeyFormValues {
  name: string;
  allowed_models?: string[];
  rpm_limit_input?: string;
  tpm_limit_input?: string;
}

function EditKeyModal({
  record,
  isOwner,
  onClose
}: {
  record: KeySummary | null;
  isOwner: boolean;
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<EditKeyFormValues>();

  const modelsQuery = useQuery({
    queryKey: ['portal-models'],
    queryFn: () => listPortalModels(),
    enabled: record !== null
  });

  const editMutation = useMutation({
    mutationFn: (input: {
      id: string;
      name: string;
      allowed_models: string[];
      rpm_limit?: number | null;
      tpm_limit?: number | null;
    }) =>
      updateKey(input.id, {
        name: input.name,
        allowed_models: input.allowed_models,
        ...(isOwner
          ? {
              rpm_limit: input.rpm_limit ?? null,
              tpm_limit: input.tpm_limit ?? null
            }
          : {})
      })
  });

  const handleSubmit = async (values: EditKeyFormValues) => {
    if (!record) {
      return;
    }
    const rpmLimit = isOwner
      ? parseRateLimitInput(values.rpm_limit_input, RPM_LIMIT_MAX)
      : null;
    const tpmLimit = isOwner
      ? parseRateLimitInput(values.tpm_limit_input, TPM_LIMIT_MAX)
      : null;
    if (rpmLimit === undefined || tpmLimit === undefined) {
      return;
    }
    try {
      await editMutation.mutateAsync({
        id: record.id,
        name: values.name.trim(),
        allowed_models: values.allowed_models ?? [],
        ...(isOwner
          ? { rpm_limit: rpmLimit, tpm_limit: tpmLimit }
          : {})
      });
      notification.success({ message: 'Key 已更新' });
      await queryClient.invalidateQueries({ queryKey: ['portal-keys'] });
      onClose();
    } catch (error) {
      showApiError(notification, error, '更新 Key 失败');
    }
  };

  return (
    <Modal
      open={record !== null}
      title="编辑 Key"
      okText="保存"
      cancelText="取消"
      confirmLoading={editMutation.isPending}
      onOk={() => form.submit()}
      onCancel={onClose}
      destroyOnHidden
    >
      <Form<EditKeyFormValues>
        form={form}
        layout="vertical"
        requiredMark={false}
        preserve={false}
        initialValues={{
          name: record?.name ?? '',
          allowed_models: record?.allowed_models ?? [],
          rpm_limit_input:
            isOwner &&
            record?.rpm_limit !== null &&
            record?.rpm_limit !== undefined
              ? String(record.rpm_limit)
              : '',
          tpm_limit_input:
            isOwner &&
            record?.tpm_limit !== null &&
            record?.tpm_limit !== undefined
              ? String(record.tpm_limit)
              : ''
        }}
        onFinish={handleSubmit}
      >
        <Form.Item
          label="名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入 Key 名称' },
            { max: 64, message: '名称不能超过 64 个字符' }
          ]}
        >
          <Input
            maxLength={64}
            autoComplete="off"
            aria-label="Key 名称"
          />
        </Form.Item>
        <Form.Item
          label="可访问模型"
          name="allowed_models"
          extra="不选择任何模型时，该 Key 将无法访问任何模型"
        >
          <Select
            mode="multiple"
            allowClear
            showSearch
            optionFilterProp="label"
            placeholder="不选择任何模型时，该 Key 将无法访问任何模型"
            aria-label="可访问模型"
            options={(modelsQuery.data?.items ?? []).map((model) => ({
              label: model.name,
              value: model.name
            }))}
          />
        </Form.Item>
        {isOwner && (
          <>
            <Form.Item
              label="RPM 限额（次/分钟，可选）"
              name="rpm_limit_input"
              rules={[
                { validator: createRateLimitValidator('RPM', RPM_LIMIT_MAX) }
              ]}
            >
              <Input
                autoComplete="off"
                placeholder="不填表示不限额"
                aria-label="RPM 限额（次/分钟，可选）"
              />
            </Form.Item>
            <Form.Item
              label="TPM 限额（Token/分钟，可选）"
              name="tpm_limit_input"
              rules={[
                { validator: createRateLimitValidator('TPM', TPM_LIMIT_MAX) }
              ]}
            >
              <Input
                autoComplete="off"
                placeholder="不填表示不限额"
                aria-label="TPM 限额（Token/分钟，可选）"
              />
            </Form.Item>
          </>
        )}
      </Form>
    </Modal>
  );
}

function KeySecretCopyButton({ record }: { record: KeySummary }) {
  const { notification } = App.useApp();
  const [loading, setLoading] = useState(false);
  const { copy, copied, error } = useCopyToClipboard({
    onResult: (result) => {
      if (!result.ok) {
        notification.error({
          message: '复制失败，请手动复制',
          description: `${result.error ?? '剪贴板不可用'}；请重试或重新创建该 Key 后再复制。`
        });
      }
    }
  });
  const unavailable = record.secret_available === false;

  const handleCopy = async () => {
    if (unavailable || loading) {
      return;
    }
    setLoading(true);
    try {
      const response = await getKeySecret(record.id);
      const secret = typeof response?.key === 'string' ? response.key : '';
      if (!secret) {
        notification.error({
          message: '获取完整 Key 失败',
          description: '未返回完整 Key，请稍后重试或删除后重新创建该 Key。'
        });
        return;
      }
      const result = await copy(secret);
      if (result.ok) {
        notification.success({
          message: '完整 Key 已复制',
          description: '请妥善保管，切勿泄露。'
        });
      }
    } catch (requestError) {
      const details = describeApiError(requestError, '获取完整 Key 失败');
      notification.error({
        message: details.message,
        description: [details.description, '请稍后重试；若该 Key 已不可复制，请删除后重新创建。']
          .filter(Boolean)
          .join(' · ')
      });
    } finally {
      setLoading(false);
    }
  };

  const button = (
    <Button
      type="link"
      size="small"
      loading={loading}
      disabled={unavailable}
      onClick={() => void handleCopy()}
    >
      {copied ? '已复制' : error ? '复制失败' : '复制'}
    </Button>
  );

  if (unavailable) {
    return (
      <Tooltip title="该 Key 需重新创建后才能复制">
        <span>{button}</span>
      </Tooltip>
    );
  }
  return button;
}

function KeyQuotaModal({
  record,
  onClose
}: {
  record: KeySummary | null;
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [input, setInput] = useState<string>('');
  const [loaded, setLoaded] = useState(false);

  const quotaQuery = useQuery({
    queryKey: ['portal-key-quota', record?.id],
    queryFn: () => getKeyQuota(record!.id),
    enabled: record !== null
  });

  useEffect(() => {
    if (!quotaQuery.data || loaded) {
      return;
    }
    setInput(
      quotaQuery.data.monthly_token_limit === null
        ? ''
        : String(quotaQuery.data.monthly_token_limit)
    );
    setLoaded(true);
  }, [quotaQuery.data, loaded]);

  const saveMutation = useMutation({
    mutationFn: (limit: number | null) => setKeyQuota(record!.id, limit)
  });

  const handleSave = async () => {
    const trimmed = input.trim();
    const limit = trimmed === '' ? null : Number(trimmed);
    if (
      limit !== null &&
      (!Number.isInteger(limit) || limit <= 0 || limit > 1_000_000_000_000)
    ) {
      notification.error({
        message: '请输入正整数月度 Token 配额，留空表示取消配额预警'
      });
      return;
    }
    try {
      await saveMutation.mutateAsync(limit);
      notification.success({ message: 'API Key 配额已保存' });
      await queryClient.invalidateQueries({ queryKey: ['portal-notifications'] });
      await queryClient.invalidateQueries({
        queryKey: ['portal-key-quota', record?.id]
      });
      onClose();
    } catch (error) {
      showApiError(notification, error, '保存 API Key 配额失败');
    }
  };

  const quota: KeyQuota | undefined = quotaQuery.data;
  return (
    <Modal
      open={record !== null}
      title={`月度配额预警${record ? ` · ${record.name}` : ''}`}
      onCancel={onClose}
      onOk={() => void handleSave()}
      okText="保存"
      cancelText="取消"
      confirmLoading={saveMutation.isPending}
      destroyOnClose
    >
      <Space direction="vertical" style={{ width: '100%' }} size="middle">
        <Text type="secondary">
          设置 API Key 的月度 Token 软配额；当前自然月用量达到 80% 时会生成站内预警通知。留空并保存可取消预警。
        </Text>
        <Input
          value={input}
          onChange={(event) => setInput(event.target.value)}
          placeholder="例如 10000000（留空表示不设配额）"
          aria-label="月度 Token 配额"
        />
        {quota && (
          <Text type="secondary">
            本月已使用 {quota.monthly_tokens_used} tokens
            {quota.usage_percent !== null ? `（${quota.usage_percent}%）` : ''}
            {quota.alert ? ' · 已触发 80% 预警' : ''}
          </Text>
        )}
      </Space>
    </Modal>
  );
}

export function KeysPage() {
  const { notification } = App.useApp();
  const { user, tenant } = useAuth();
  const queryClient = useQueryClient();

  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [status, setStatus] = useState<KeyStatus | undefined>(undefined);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [assigning, setAssigning] = useState<KeySummary | null>(null);
  const [editing, setEditing] = useState<KeySummary | null>(null);
  const [quotaKey, setQuotaKey] = useState<KeySummary | null>(null);

  const isOwner = user?.role === 'owner';

  const listQuery = useQuery({
    queryKey: ['portal-keys', page, pageSize, status, keyword],
    queryFn: () =>
      listKeys({ status, page, page_size: pageSize, keyword: keyword || undefined })
  });

  const membersQuery = useQuery({
    queryKey: ['portal-members', 'all'],
    queryFn: async () => {
      const result = await fetchAllPages(
        (page, pageSize) => listMembersRequest({ page, pageSize }),
        { pageSize: 100, maxItems: 2000 }
      );
      return result.items;
    },
    enabled: isOwner
  });

  const statusMutation = useMutation({
    mutationFn: (input: { id: string; status: KeyStatus }) =>
      updateKey(input.id, { status: input.status })
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteKey(id)
  });
  const reviewMutation = useMutation({
    mutationFn: (input: { id: string; action: 'approve' | 'reject' }) =>
      input.action === 'approve'
        ? approveKey(input.id)
        : rejectKey(input.id)
  });

  if (!user) {
    return null;
  }

  const invalidateList = () =>
    queryClient.invalidateQueries({ queryKey: ['portal-keys'] });

  const applySearch = (value: string) => {
    const nextKeyword = value.trim();
    if (nextKeyword === keyword && page === 1) {
      void listQuery.refetch();
      return;
    }
    setKeyword(nextKeyword);
    setPage(1);
  };

  const handleToggleStatus = async (record: KeySummary) => {
    const next: KeyStatus = record.status === 'active' ? 'disabled' : 'active';
    try {
      await statusMutation.mutateAsync({ id: record.id, status: next });
      notification.success({
        message: next === 'active' ? 'Key 已启用' : 'Key 已停用'
      });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '更新 Key 状态失败');
    }
  };

  const handleDelete = async (record: KeySummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: 'Key 已删除' });
      await invalidateList();
    } catch (error) {
      showApiError(notification, error, '删除 Key 失败');
    }
  };

  const handleReview = async (
    record: KeySummary,
    action: 'approve' | 'reject'
  ) => {
    try {
      await reviewMutation.mutateAsync({ id: record.id, action });
      notification.success({
        message: action === 'approve' ? 'Key 已通过审批' : 'Key 已拒绝'
      });
      await invalidateList();
    } catch (error) {
      showApiError(
        notification,
        error,
        action === 'approve' ? '通过 Key 审批失败' : '拒绝 Key 审批失败'
      );
    }
  };

  const columns: TableProps<KeySummary>['columns'] = [
    {
      title: '名称',
      dataIndex: 'name',
      key: 'name',
      width: 90,
      render: (value: string) => ellipsisText(value)
    },
    {
      title: '前缀',
      dataIndex: 'key_prefix',
      key: 'key_prefix',
      width: 90,
      render: (value: string) => (
        <span className="keys-table__ellipsis" title={value}>
          <Text code style={{ fontFamily: 'monospace' }}>
            {value}
          </Text>
        </span>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      width: 60,
      render: (value: KeyStatus) => {
        const meta = STATUS_META[value];
        return <Tag color={meta?.color}>{meta?.label ?? value}</Tag>;
      }
    },
    {
      title: '审批',
      dataIndex: 'approval_status',
      key: 'approval_status',
      width: 150,
      render: (value: KeyApprovalStatus, record) => {
        const meta = APPROVAL_META[value];
        return (
          <div className="keys-table__approval">
            <Tag color={meta?.color}>{meta?.label ?? value}</Tag>
            {isOwner && value === 'pending' && (
              <>
                <Button
                  type="link"
                  size="small"
                  loading={
                    reviewMutation.isPending &&
                    reviewMutation.variables?.id === record.id &&
                    reviewMutation.variables?.action === 'approve'
                  }
                  disabled={reviewMutation.isPending}
                  onClick={() => void handleReview(record, 'approve')}
                >
                  通过
                </Button>
                <Popconfirm
                  title="确认拒绝该 Key？"
                  okText="拒绝"
                  cancelText="取消"
                  okButtonProps={{ danger: true }}
                  onConfirm={() => void handleReview(record, 'reject')}
                >
                  <Button
                    type="link"
                    size="small"
                    danger
                    loading={
                      reviewMutation.isPending &&
                      reviewMutation.variables?.id === record.id &&
                      reviewMutation.variables?.action === 'reject'
                    }
                    disabled={reviewMutation.isPending}
                  >
                    拒绝
                  </Button>
                </Popconfirm>
              </>
            )}
          </div>
        );
      }
    },
    {
      title: '模型范围',
      dataIndex: 'allowed_models',
      key: 'allowed_models',
      width: 240,
      render: (value: string[]) => {
        if (value.length === 0) {
          return <Text type="secondary">无法访问任何模型</Text>;
        }
        const visible = value.slice(0, MAX_VISIBLE_MODELS);
        const hiddenCount = value.length - visible.length;
        return (
          <Space size={[4, 4]} className="keys-table__models">
            {visible.map((name) => (
              <Tooltip key={name} title={name}>
                <Tag className="keys-table__model-tag">{name}</Tag>
              </Tooltip>
            ))}
            {hiddenCount > 0 && (
              <Tooltip title={value.join('、')}>
                <Tag className="keys-table__model-tag">+{hiddenCount}</Tag>
              </Tooltip>
            )}
          </Space>
        );
      }
    },
    {
      title: '创建者',
      dataIndex: 'created_by_name',
      key: 'created_by_name',
      width: 68,
      render: (value: string) => ellipsisText(value)
    },
    {
      title: '分配对象',
      dataIndex: 'assigned_user_name',
      key: 'assigned_user_name',
      width: 76,
      render: (value: string | null) => ellipsisText(value ?? '—')
    },
    {
      title: '速率限制',
      key: 'rate_limit',
      width: 168,
      render: (_, record) => {
        const unlimited =
          record.rpm_limit === null && record.tpm_limit === null;
        const text = unlimited
          ? '不限额'
          : `RPM ${record.rpm_limit ?? '不限'} · TPM ${record.tpm_limit ?? '不限'}`;
        return (
          <span
            className="keys-table__ellipsis keys-table__rate-limit"
            title={text}
          >
            <Text type={unlimited ? 'secondary' : undefined}>{text}</Text>
          </span>
        );
      }
    },
    {
      title: '最近使用',
      dataIndex: 'last_used_at',
      key: 'last_used_at',
      width: 74,
      render: (value: string | null) => ellipsisText(formatTime(value))
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 136,
      render: (value: string) => ellipsisText(formatTime(value))
    },
    {
      title: '操作',
      key: 'actions',
      width: 208,
      render: (_, record) => {
        const manageable = isOwner || record.created_by === user.id;
        const actions = (
          <div className="keys-table__actions">
            <KeySecretCopyButton record={record} />
            <Button
              type="link"
              size="small"
              disabled={!manageable}
              onClick={() => void handleToggleStatus(record)}
            >
              {record.status === 'active' ? '停用' : '启用'}
            </Button>
            <Button
              type="link"
              size="small"
              disabled={!manageable}
              onClick={() => setEditing(record)}
            >
              编辑
            </Button>
            <Button
              type="link"
              size="small"
              disabled={!manageable}
              onClick={() => setQuotaKey(record)}
            >
              配额
            </Button>
            {isOwner &&
              (record.created_by_role === 'owner' ? (
                <Button
                  type="link"
                  size="small"
                  onClick={() => setAssigning(record)}
                >
                  分配
                </Button>
              ) : (
                <Tooltip title="成员创建的 Key 不支持分配">
                  <span>
                    <Button type="link" size="small" disabled>
                      分配
                    </Button>
                  </span>
                </Tooltip>
              ))}
            {manageable ? (
              <Popconfirm
                title="确认删除该 Key？"
                description="删除后使用该密钥的调用将立即失效，且不可恢复"
                okText="删除"
                cancelText="取消"
                okButtonProps={{ danger: true }}
                onConfirm={() => handleDelete(record)}
              >
                <Button type="link" size="small" danger>
                  删除
                </Button>
              </Popconfirm>
            ) : (
              <Button type="link" size="small" danger disabled>
                删除
              </Button>
            )}
          </div>
        );
        if (manageable) {
          return actions;
        }
        return (
          <Tooltip title="管理员分配的 Key 仅可查看，不能停用、编辑或删除">
            {actions}
          </Tooltip>
        );
      }
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载 API Key 列表失败')
    : null;

  const members = membersQuery.data ?? [];

  return (
    <PageContainer
      title="API Key"
      subtitle="密钥可在列表按需复制，请妥善保管并在泄露后立即删除重建"
      extra={
        <Button
          type="primary"
          icon={<PlusOutlined aria-hidden="true" />}
          onClick={() => setCreateOpen(true)}
        >
          创建 Key
        </Button>
      }
    >
      <Card title="租户 API Key" className="portal-card">
        <div className="portal-scope-note">
          <InfoCircleOutlined aria-hidden="true" />
          <Text type="secondary">
            租户管理员可管理本租户全部 Key；成员可管理自己创建的 Key，分配给自己的 Key 仅可查看。
            {(tenant?.rpm_limit ?? null) !== null ||
            (tenant?.tpm_limit ?? null) !== null
              ? ` 租户上限：${
                  tenant?.rpm_limit !== null && tenant?.rpm_limit !== undefined
                    ? `RPM ${tenant.rpm_limit}`
                    : 'RPM 不限'
                } · ${
                  tenant?.tpm_limit !== null && tenant?.tpm_limit !== undefined
                    ? `TPM ${tenant.tpm_limit}`
                    : 'TPM 不限'
                }；所有 Key 共享该上限。`
              : ''}
          </Text>
        </div>
        <div className="portal-filter-bar" role="search" aria-label="API Key 筛选">
          <div className="portal-filter-field portal-filter-field--compact">
            <span className="portal-filter-label">状态</span>
            <Select
              allowClear
              value={status}
              placeholder="全部状态"
              aria-label="筛选 Key 状态"
              options={STATUS_OPTIONS}
              style={{ width: 140 }}
              onChange={(value) => {
                setStatus(value);
                setPage(1);
              }}
            />
          </div>
          <div className="portal-filter-field portal-filter-field--grow">
            <span className="portal-filter-label">搜索</span>
            <Input.Search
              allowClear
              value={searchText}
              onChange={(event) => setSearchText(event.target.value)}
              onSearch={applySearch}
              placeholder="搜索名称或前缀"
              aria-label="搜索 API Key"
              enterButton="搜索"
              style={{ width: '100%' }}
            />
          </div>
          <span className="portal-filter-count">
            共 {listQuery.data?.total ?? 0} 个 Key
          </span>
        </div>
        {listError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={listError.message}
            description={listError.description}
          />
        )}
        <Table<KeySummary>
          tableLayout="fixed"
          className="keys-table"
          rowKey="id"
          columns={columns}
          dataSource={listQuery.data?.items ?? []}
          loading={listQuery.isFetching}
          locale={{ emptyText: '暂无 API Key' }}
          scroll={{ x: 1362 }}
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
      </Card>
      <CreateKeyModal
        open={createOpen}
        isOwner={isOwner}
        members={members}
        onClose={() => setCreateOpen(false)}
      />
      <AssignKeyModal
        key={assigning?.id ?? 'assign-none'}
        record={assigning}
        members={members}
        onClose={() => setAssigning(null)}
      />
      <EditKeyModal
        key={editing?.id ?? 'edit-none'}
        record={editing}
        isOwner={isOwner}
        onClose={() => setEditing(null)}
      />
      <KeyQuotaModal
        key={quotaKey?.id ?? 'quota-none'}
        record={quotaKey}
        onClose={() => setQuotaKey(null)}
      />
    </PageContainer>
  );
}
