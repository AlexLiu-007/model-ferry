import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Checkbox,
  Drawer,
  Empty,
  Form,
  Input,
  Modal,
  Popconfirm,
  Space,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useEffect, useState } from 'react';
import {
  activateModelVersion,
  createModelVersion,
  deleteModelVersion,
  formatVersionPriceSummary,
  listModelVersions,
  updateModelVersion,
  type ModelVersionSummary
} from '../../api/modelVersions';
import type { ModelAliasSummary } from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';

interface VersionManagerDrawerProps {
  alias: ModelAliasSummary | null;
  onClose: () => void;
}

interface CreateVersionFormValues {
  version: string;
  description?: string;
  copy: boolean;
}

interface EditVersionFormValues {
  description?: string;
}

const VERSION_PATTERN = /^[A-Za-z0-9._-]{1,32}$/;

export function VersionManagerDrawer({
  alias,
  onClose
}: VersionManagerDrawerProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const aliasId = alias?.id ?? '';
  const [createOpen, setCreateOpen] = useState(false);
  const [createCopyDefault, setCreateCopyDefault] = useState(true);
  const [editing, setEditing] = useState<ModelVersionSummary | null>(null);
  const [createForm] = Form.useForm<CreateVersionFormValues>();
  const [editForm] = Form.useForm<EditVersionFormValues>();

  useEffect(() => {
    if (!alias) {
      setCreateOpen(false);
      setEditing(null);
    }
  }, [alias]);

  const versionsQuery = useQuery({
    queryKey: ['model-versions', aliasId],
    queryFn: () => listModelVersions(aliasId),
    enabled: alias !== null
  });

  const versions = versionsQuery.data?.items ?? [];
  const activeVersion =
    versions.find((version) => version.status === 'active') ?? null;

  const invalidate = async () => {
    await Promise.all([
      queryClient.invalidateQueries({
        queryKey: ['model-versions', aliasId]
      }),
      queryClient.invalidateQueries({ queryKey: ['model-aliases'] }),
      queryClient.invalidateQueries({ queryKey: ['route-targets'] }),
      queryClient.invalidateQueries({ queryKey: ['route-targets-global'] }),
      queryClient.invalidateQueries({ queryKey: ['model-prices'] })
    ]);
  };

  const createMutation = useMutation({
    mutationFn: (values: CreateVersionFormValues) => {
      const copyFromId =
        values.copy && versions.length > 0 ? activeVersion?.id ?? null : null;
      return createModelVersion(aliasId, {
        version: values.version.trim(),
        description: (values.description ?? '').trim(),
        copy_from_version_id: copyFromId
      });
    }
  });

  const activateMutation = useMutation({
    mutationFn: (version: ModelVersionSummary) =>
      activateModelVersion(aliasId, version.id)
  });

  const updateMutation = useMutation({
    mutationFn: ({
      version,
      description
    }: {
      version: ModelVersionSummary;
      description?: string;
    }) =>
      updateModelVersion(aliasId, version.id, {
        description: (description ?? '').trim()
      })
  });

  const deleteMutation = useMutation({
    mutationFn: (version: ModelVersionSummary) =>
      deleteModelVersion(aliasId, version.id)
  });

  const handleCreate = async (values: CreateVersionFormValues) => {
    try {
      await createMutation.mutateAsync(values);
      notification.success({ message: '版本已创建' });
      setCreateOpen(false);
      createForm.resetFields();
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '创建版本失败');
    }
  };

  const handleActivate = async (version: ModelVersionSummary) => {
    try {
      await activateMutation.mutateAsync(version);
      notification.success({ message: `版本 ${version.version} 已切换生效` });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '切换生效版本失败');
    }
  };

  const handleEditDescription = async (values: EditVersionFormValues) => {
    if (!editing) {
      return;
    }
    try {
      await updateMutation.mutateAsync({
        version: editing,
        description: values.description
      });
      notification.success({ message: '版本描述已更新' });
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '更新版本描述失败');
    }
  };

  const handleDelete = async (version: ModelVersionSummary) => {
    try {
      await deleteMutation.mutateAsync(version);
      queryClient.setQueryData<{ items: ModelVersionSummary[] }>(
        ['model-versions', aliasId],
        (current) =>
          current
            ? {
                items: current.items.filter((item) => item.id !== version.id)
              }
            : current
      );
      notification.success({ message: `版本 ${version.version} 已删除` });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除版本失败');
    }
  };

  const columns: TableProps<ModelVersionSummary>['columns'] = [
    {
      title: '版本',
      dataIndex: 'version',
      key: 'version',
      render: (value: string) => <Typography.Text strong>{value}</Typography.Text>
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ModelVersionSummary['status']) =>
        value === 'active' ? (
          <Tag color="green">生效</Tag>
        ) : (
          <Tag>停用</Tag>
        )
    },
    {
      title: '描述',
      dataIndex: 'description',
      key: 'description',
      render: (value: string | undefined) => value || '—'
    },
    {
      title: '路由数',
      dataIndex: 'route_count',
      key: 'route_count'
    },
    {
      title: '价格摘要',
      key: 'price_summary',
      render: (_, record) => formatVersionPriceSummary(record.price_summary)
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) =>
        dayjs(value).format('YYYY-MM-DD HH:mm:ss')
    },
    {
      title: '激活时间',
      dataIndex: 'activated_at',
      key: 'activated_at',
      render: (value: string | null) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '—'
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => {
        const isLastVersion = versions.length <= 1;
        const deleteTitle = isLastVersion
          ? `删除最后一个版本 ${record.version}？`
          : record.status === 'active'
            ? `删除生效版本 ${record.version}？`
            : `删除版本 ${record.version}？`;
        const deleteDescription = isLastVersion
          ? '删除后模型将变为无版本（未上架，门户不可见）'
          : record.status === 'active'
            ? '将自动切换到剩余最新版本'
            : '该版本下路由与价格将一并删除';
        return (
          <Space size="small">
            {record.status === 'active' ? (
              <Button type="link" size="small" disabled>
                切换生效
              </Button>
            ) : (
              <Popconfirm
                title={`切换版本 ${record.version} 为生效版本？`}
                description="切换后新请求将使用该版本路由与价格，历史版本与售价保留"
                okText="确认切换"
                cancelText="取消"
                onConfirm={() => handleActivate(record)}
              >
                <Button type="link" size="small">
                  切换生效
                </Button>
              </Popconfirm>
            )}
            <Button
              type="link"
              size="small"
              onClick={() => setEditing(record)}
            >
              编辑描述
            </Button>
            <Popconfirm
              title={deleteTitle}
              description={deleteDescription}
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
        );
      }
    }
  ];

  const versionsError = versionsQuery.isError
    ? describeApiError(versionsQuery.error, '加载模型版本失败')
    : null;

  return (
    <>
      <Drawer
        open={alias !== null}
        placement="right"
        width={960}
        title={alias ? `版本管理 · ${alias.name}` : '版本管理'}
        onClose={onClose}
        destroyOnHidden
        extra={
          <Button
            type="primary"
            onClick={() => {
              setCreateCopyDefault(versions.length > 0);
              setCreateOpen(true);
            }}
          >
            新建版本
          </Button>
        }
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 12 }}
          message="同时仅一个版本生效；切换生效版本或新建版本后，路由目标与价格均按版本独立保存，历史版本与售价保留。"
        />
        {versionsError && (
          <Alert
            type="error"
            showIcon
            message={versionsError.message}
            description={versionsError.description}
            style={{ marginBottom: 12 }}
          />
        )}
        <Table<ModelVersionSummary>
          rowKey="id"
          columns={columns}
          dataSource={versions}
          loading={versionsQuery.isFetching}
          locale={{
            emptyText: (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description="暂无版本"
              />
            )
          }}
          pagination={false}
        />
      </Drawer>
      <Modal
        open={createOpen}
        title="新建版本"
        okText="创建"
        cancelText="取消"
        confirmLoading={createMutation.isPending}
        onOk={() => createForm.submit()}
        onCancel={() => setCreateOpen(false)}
        destroyOnHidden
      >
        <Form
          form={createForm}
          layout="vertical"
          preserve={false}
          requiredMark={false}
          initialValues={{
            version: '',
            description: '',
            copy: createCopyDefault && versions.length > 0
          }}
          onFinish={(values) => void handleCreate(values)}
        >
          <Form.Item
            label="版本号"
            name="version"
            extra="1~32 位字母、数字或 . _ -，如 v2"
            rules={[
              { required: true, whitespace: true, message: '请输入版本号' },
              {
                pattern: VERSION_PATTERN,
                message: '版本号仅支持字母、数字与 . _ - 字符（1~32 位）'
              }
            ]}
          >
            <Input
              maxLength={32}
              autoComplete="off"
              aria-label="版本号"
              placeholder="如 v2"
            />
          </Form.Item>
          <Form.Item
            label="描述"
            name="description"
            rules={[{ max: 500, message: '描述不能超过 500 个字符' }]}
          >
            <Input.TextArea rows={3} aria-label="版本描述" />
          </Form.Item>
          <Form.Item name="copy" valuePropName="checked">
            <Checkbox disabled={versions.length === 0}>
              复制当前生效版本路由与价格
            </Checkbox>
          </Form.Item>
        </Form>
      </Modal>
      <Modal
        open={editing !== null}
        title={editing ? `编辑版本描述 · ${editing.version}` : '编辑版本描述'}
        okText="保存"
        cancelText="取消"
        confirmLoading={updateMutation.isPending}
        onOk={() => editForm.submit()}
        onCancel={() => setEditing(null)}
        destroyOnHidden
      >
        <Form
          form={editForm}
          layout="vertical"
          preserve={false}
          requiredMark={false}
          initialValues={{ description: editing?.description ?? '' }}
          onFinish={(values) => void handleEditDescription(values)}
        >
          <Form.Item
            label="版本描述"
            name="description"
            rules={[{ max: 500, message: '描述不能超过 500 个字符' }]}
          >
            <Input.TextArea rows={3} aria-label="版本描述" />
          </Form.Item>
        </Form>
      </Modal>
    </>
  );
}
