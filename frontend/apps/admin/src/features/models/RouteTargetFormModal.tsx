import { useQuery } from '@tanstack/react-query';
import { Alert, Form, Input, InputNumber, Modal, Select } from 'antd';
import { useEffect } from 'react';
import type { ChannelSummary } from '../../api/channels';
import { listModelVersions } from '../../api/modelVersions';
import type { ModelAliasSummary } from '../../api/models';
import type { RouteTargetTransform } from '../../api/route-targets';
import { DEFAULT_PROTOCOL, PROTOCOL_OPTIONS } from '../../utils/protocols';
import { MODEL_NAME_PATTERN, TRANSFORM_OPTIONS } from './constants';

export interface RouteTargetFormRecord {
  id: string;
  alias_id: string;
  alias_name?: string;
  version_id?: string;
  version?: string;
  is_active_version?: boolean;
  channel_id: string;
  upstream_model: string;
  priority: number;
  weight: number;
  transform: RouteTargetTransform;
  capabilities: string[];
  protocols: string[];
}

export interface RouteTargetFormValues {
  alias_id: string;
  version_id?: string;
  channel_id: string;
  upstream_model: string;
  priority: number;
  weight: number;
  transform: RouteTargetTransform;
  capabilities?: string[];
  protocols: string[];
}

interface RouteTargetFormModalProps {
  open: boolean;
  record: RouteTargetFormRecord | null;
  aliases: ModelAliasSummary[];
  defaultAliasId?: string;
  channels: ChannelSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: RouteTargetFormValues) => Promise<void>;
}

function channelOptionLabel(channel: ChannelSummary): string {
  const baseHost = channelBaseHost(channel.base_url);
  return baseHost ? `${channel.name}（${baseHost}）` : channel.name;
}

function channelBaseHost(baseUrl: string): string {
  if (!baseUrl) {
    return '';
  }
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

export function RouteTargetFormModal({
  open,
  record,
  aliases,
  defaultAliasId,
  channels,
  submitting,
  onCancel,
  onSubmit
}: RouteTargetFormModalProps) {
  const [form] = Form.useForm<RouteTargetFormValues>();
  const isEdit = record !== null;
  const selectedAliasId = Form.useWatch('alias_id', form);

  const versionsQuery = useQuery({
    queryKey: ['model-versions', selectedAliasId ?? ''],
    queryFn: () => listModelVersions(selectedAliasId as string),
    enabled: open && !isEdit && Boolean(selectedAliasId)
  });
  const aliasVersions = versionsQuery.data?.items;
  const versionOptions = (aliasVersions ?? []).map((version) => ({
    label: `${version.version}（${version.status === 'active' ? '生效' : '停用'}）`,
    value: version.id
  }));
  const selectedAliasHasNoVersions =
    !isEdit &&
    Boolean(selectedAliasId) &&
    versionsQuery.isSuccess &&
    (aliasVersions?.length ?? 0) === 0;

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      alias_id: record?.alias_id ?? defaultAliasId ?? undefined,
      version_id: record?.version_id ?? undefined,
      channel_id: record?.channel_id ?? undefined,
      upstream_model: record?.upstream_model ?? '',
      priority: record?.priority ?? 100,
      weight: record?.weight ?? 1,
      transform: record?.transform ?? 'passthrough',
      capabilities: record?.capabilities ?? [],
      protocols: record?.protocols ?? [DEFAULT_PROTOCOL]
    });
  }, [defaultAliasId, form, open, record]);

  useEffect(() => {
    if (!open || isEdit) {
      return;
    }
    form.setFieldsValue({ version_id: undefined });
  }, [form, isEdit, open, selectedAliasId]);

  useEffect(() => {
    if (!open || isEdit || !aliasVersions || aliasVersions.length === 0) {
      return;
    }
    const activeVersion =
      aliasVersions.find((version) => version.status === 'active') ??
      aliasVersions[0];
    const current = form.getFieldValue('version_id') as string | undefined;
    if (!current || !aliasVersions.some((version) => version.id === current)) {
      form.setFieldsValue({ version_id: activeVersion.id });
    }
  }, [aliasVersions, form, isEdit, open]);
  const aliasOptions: { label: string; value: string }[] = aliases.map(
    (alias) => ({
      label: alias.owned_by ? `${alias.name}（${alias.owned_by}）` : alias.name,
      value: alias.id
    })
  );
  if (
    record &&
    !aliasOptions.some((option) => option.value === record.alias_id)
  ) {
    const existing = aliases.find((alias) => alias.id === record.alias_id);
    if (existing) {
      aliasOptions.unshift({
        label: existing.owned_by
          ? `${existing.name}（${existing.owned_by}）`
          : existing.name,
        value: existing.id
      });
    } else if (record.alias_name) {
      aliasOptions.unshift({
        label: record.alias_name,
        value: record.alias_id
      });
    }
  }
  const channelOptions = channels
    .filter(
      (channel) =>
        channel.status === 'active' || channel.id === record?.channel_id
    )
    .map((channel) => {
      const label = channelOptionLabel(channel);
      return {
        label,
        value: channel.id,
        title: label
      };
    });

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑路由目标' : '新建路由目标'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      okButtonProps={{
        disabled: selectedAliasHasNoVersions
      }}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-route-target'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          alias_id: record?.alias_id ?? defaultAliasId ?? undefined,
          version_id: record?.version_id ?? undefined,
          channel_id: record?.channel_id ?? undefined,
          upstream_model: record?.upstream_model ?? '',
          priority: record?.priority ?? 100,
          weight: record?.weight ?? 1,
          transform: record?.transform ?? 'passthrough',
          capabilities: record?.capabilities ?? [],
          protocols: record?.protocols ?? [DEFAULT_PROTOCOL]
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="模型别名"
          name="alias_id"
          rules={[{ required: true, message: '请选择模型别名' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            disabled={isEdit}
            options={aliasOptions}
            aria-label="模型别名"
            placeholder="选择模型别名"
          />
        </Form.Item>
        {isEdit ? (
          <Form.Item label="版本">
            <Input
              disabled
              aria-label="版本"
              value={record?.version ?? '—'}
            />
          </Form.Item>
        ) : (
          <>
            {selectedAliasHasNoVersions && (
              <Alert
                type="warning"
                showIcon
                style={{ marginBottom: 12 }}
                message="该模型暂无版本，请先在版本管理中创建版本"
              />
            )}
            <Form.Item
              label="版本"
              name="version_id"
              rules={[
                {
                  required: true,
                  message: selectedAliasHasNoVersions
                    ? '该模型暂无版本，请先在版本管理中创建版本'
                    : '请选择版本'
                }
              ]}
            >
              <Select
                options={versionOptions}
                loading={versionsQuery.isLoading}
                disabled={!selectedAliasId || selectedAliasHasNoVersions}
                aria-label="版本"
                placeholder={
                  selectedAliasHasNoVersions
                    ? '该模型暂无版本，请先在版本管理中创建版本'
                    : selectedAliasId
                      ? '选择版本（默认生效版本）'
                      : '请先选择模型别名'
                }
              />
            </Form.Item>
          </>
        )}
        <Form.Item
          label="渠道"
          name="channel_id"
          rules={[{ required: true, message: '请选择渠道' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            options={channelOptions}
            aria-label="路由渠道"
            placeholder="选择渠道"
          />
        </Form.Item>
        <Form.Item
          label="上游协议"
          name="protocols"
          extra="可多选，保持选择顺序；默认 OpenAI Chat（openai_chat）"
          rules={[
            {
              validator: (_, value: string[] | undefined) =>
                (value ?? []).length > 0
                  ? Promise.resolve()
                  : Promise.reject(new Error('请至少选择一个上游协议'))
            }
          ]}
        >
          <Select
            mode="multiple"
            showSearch
            optionFilterProp="label"
            options={PROTOCOL_OPTIONS}
            aria-label="上游协议"
            placeholder="选择上游协议"
          />
        </Form.Item>
        <Form.Item
          label="上游模型名"
          name="upstream_model"
          rules={[
            { required: true, whitespace: true, message: '请输入上游模型名' },
            { max: 128, message: '上游模型名不能超过 128 个字符' },
            {
              pattern: MODEL_NAME_PATTERN,
              message: '上游模型名仅支持字母、数字与 . _ : / - 字符'
            }
          ]}
        >
          <Input
            maxLength={128}
            autoComplete="off"
            aria-label="上游模型名"
            placeholder="如 gpt-4o-2024-08-06"
          />
        </Form.Item>
        <Form.Item
          label="优先级"
          name="priority"
          extra="升序 = 高优先，数值越小越先尝试"
          rules={[
            { required: true, message: '请输入优先级' },
            {
              type: 'number',
              min: 0,
              max: 1000,
              message: '优先级需在 0 到 1000 之间'
            }
          ]}
        >
          <InputNumber
            precision={0}
            style={{ width: '100%' }}
            aria-label="路由优先级"
            placeholder="0-1000"
          />
        </Form.Item>
        <Form.Item
          label="权重"
          name="weight"
          rules={[
            { required: true, message: '请输入权重' },
            {
              type: 'number',
              min: 0,
              max: 1000,
              message: '权重需在 0 到 1000 之间'
            }
          ]}
        >
          <InputNumber
            precision={0}
            style={{ width: '100%' }}
            aria-label="路由权重"
            placeholder="0-1000"
          />
        </Form.Item>
        <Form.Item
          label="变换方式"
          name="transform"
          rules={[{ required: true }]}
        >
          <Select options={TRANSFORM_OPTIONS} aria-label="变换方式" />
        </Form.Item>
        <Form.Item
          label="能力覆盖（可选）"
          name="capabilities"
          extra="输入后回车添加，最多 20 项，每项 1-64 个字符"
          rules={[
            {
              validator: (_, value: string[] | undefined) => {
                const items = value ?? [];
                if (items.length > 20) {
                  return Promise.reject(
                    new Error('能力覆盖最多 20 项')
                  );
                }
                const invalid = items.find(
                  (item) => item.trim().length === 0 || item.trim().length > 64
                );
                if (invalid !== undefined) {
                  return Promise.reject(
                    new Error('每项能力需为 1-64 个字符')
                  );
                }
                return Promise.resolve();
              }
            }
          ]}
        >
          <Select
            mode="tags"
            tokenSeparators={[',']}
            options={[]}
            aria-label="能力覆盖"
            placeholder="如 vision、tools"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
