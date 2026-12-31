import { useQuery } from '@tanstack/react-query';
import { Form, InputNumber, Modal, Select } from 'antd';
import { useEffect } from 'react';
import {
  fetchAllChannelKeys,
  fetchAllChannels,
  fetchAllModelAliases,
  fetchAllTenants
} from '../../api/options';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import type {
  TenantDiscountGroup,
  TenantDiscountStatus
} from '../../api/tenant-discounts';
import { formHelp } from '../../components/formHelp';
import { MULTIPLIER_MAX, MULTIPLIER_MIN, STATUS_OPTIONS } from './constants';

export interface TenantDiscountFormValues {
  tenant_id: string;
  alias_ids: string[];
  channel_id?: string | null;
  channel_key_id?: string | null;
  discount: number;
  status: TenantDiscountStatus;
}

interface TenantDiscountFormModalProps {
  open: boolean;
  record: TenantDiscountGroup | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: TenantDiscountFormValues) => Promise<void>;
}

export function TenantDiscountFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: TenantDiscountFormModalProps) {
  const [form] = Form.useForm<TenantDiscountFormValues>();
  const channelId = Form.useWatch('channel_id', form);
  const isEdit = record !== null;

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'discount-options'],
    queryFn: fetchAllTenants,
    enabled: open
  });
  const modelsQuery = useQuery({
    queryKey: ['model-aliases', 'discount-options'],
    queryFn: fetchAllModelAliases,
    enabled: open
  });
  const channelsQuery = useQuery({
    queryKey: ['channels', 'discount-options'],
    queryFn: fetchAllChannels,
    enabled: open
  });
  const keysQuery = useQuery({
    queryKey: ['channel-keys', 'discount-options', channelId],
    queryFn: () => fetchAllChannelKeys(channelId as string),
    enabled: open && Boolean(channelId)
  });
  const optionsTruncated =
    (tenantsQuery.data?.truncated ?? false) ||
    (modelsQuery.data?.truncated ?? false) ||
    (channelsQuery.data?.truncated ?? false) ||
    (keysQuery.data?.truncated ?? false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      tenant_id: record?.tenant_id,
      alias_ids: record
        ? record.models.map((model) => model.alias_id)
        : [],
      channel_id: record?.channel_id ?? undefined,
      channel_key_id: record?.channel_key_id ?? undefined,
      discount: (record?.discount_bp ?? 10000) / 10000,
      status: record?.status ?? 'active'
    });
  }, [form, open, record]);

  const initialAliasIds = record
    ? record.models.map((model) => model.alias_id)
    : [];

  return (
    <Modal
      open={open}
      width={640}
      title={isEdit ? '编辑租户折扣' : '新建租户折扣'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <OptionsTruncatedHint truncated={optionsTruncated} />
      <Form
        key={record?.batch_id ?? 'create-tenant-discount'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          tenant_id: record?.tenant_id,
          alias_ids: initialAliasIds,
          channel_id: record?.channel_id ?? undefined,
          channel_key_id: record?.channel_key_id ?? undefined,
          discount: (record?.discount_bp ?? 10000) / 10000,
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="租户"
          name="tenant_id"
          rules={[{ required: true, message: '请选择租户' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            aria-label="租户折扣租户"
            loading={tenantsQuery.isLoading}
            options={(tenantsQuery.data?.items ?? []).map((tenant) => ({
              value: tenant.id,
              label: tenant.name
            }))}
            placeholder="选择租户"
          />
        </Form.Item>
        <Form.Item
          label="模型"
          name="alias_ids"
          tooltip={formHelp(
            isEdit
              ? '可增删模型；同一批次的模型共享租户、渠道、上游 Key、折扣与状态'
              : '可多选模型，一次为多个模型创建相同折扣，列表按批次展示为一条记录',
            420
          )}
          rules={[{ required: true, message: '请选择模型' }]}
        >
          <Select
            mode="multiple"
            showSearch
            optionFilterProp="label"
            aria-label="租户折扣模型"
            loading={modelsQuery.isLoading}
            options={(modelsQuery.data?.items ?? []).map((model) => ({
              value: model.id,
              label: model.name
            }))}
            placeholder="选择模型（可多选）"
          />
        </Form.Item>
        <Form.Item
          label="渠道（可选）"
          name="channel_id"
          tooltip={formHelp(
            '不选表示不限渠道；选择后该租户的所选模型只能走该上游渠道',
            380
          )}
        >
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            aria-label="租户折扣渠道"
            loading={channelsQuery.isLoading}
            options={(channelsQuery.data?.items ?? []).map((channel) => ({
              value: channel.id,
              label: channel.name
            }))}
            placeholder="不限渠道"
            onChange={() => form.setFieldValue('channel_key_id', undefined)}
          />
        </Form.Item>
        <Form.Item
          label="上游 Key（可选）"
          name="channel_key_id"
          tooltip={formHelp(
            '需先选择渠道；选择后只能使用该上游 Key，不选表示该渠道下任意可用 Key',
            380
          )}
        >
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            aria-label="租户折扣上游Key"
            disabled={!channelId}
            loading={keysQuery.isLoading}
            options={(keysQuery.data?.items ?? []).map((key) => ({
              value: key.id,
              label: `${key.label}（••••${key.secret_last4}）`
            }))}
            placeholder={channelId ? '不限上游 Key' : '请先选择渠道'}
          />
        </Form.Item>
        <Form.Item
          label="折扣倍率"
          name="discount"
          tooltip={formHelp(
            '1.0 表示无折扣；0.85 表示 85 折。命中租户折扣后，不再应用模型默认折扣。',
            380
          )}
          rules={[
            { required: true, message: '请输入折扣' },
            {
              type: 'number',
              min: MULTIPLIER_MIN,
              max: MULTIPLIER_MAX,
              message: '折扣需在 0.0001 到 10.0 之间'
            },
            {
              validator: (_, value: number | undefined) => {
                if (value === undefined || value === null) {
                  return Promise.resolve();
                }
                if (
                  Math.abs(value * 10000 - Math.round(value * 10000)) >= 1e-6
                ) {
                  return Promise.reject(new Error('折扣最多 4 位小数'));
                }
                return Promise.resolve();
              }
            }
          ]}
        >
          <InputNumber
            step={0.0001}
            precision={4}
            style={{ width: '100%' }}
            aria-label="租户折扣倍率"
            placeholder="1.0"
          />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="租户折扣状态" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
