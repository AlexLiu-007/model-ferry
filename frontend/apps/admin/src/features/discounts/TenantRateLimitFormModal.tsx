import { useQuery } from '@tanstack/react-query';
import { Form, InputNumber, Modal, Select } from 'antd';
import { useEffect } from 'react';
import { fetchAllModelAliases, fetchAllTenants } from '../../api/options';
import type { TenantRateLimitRecord } from '../../api/tenant-rate-limits';
import { formHelp } from '../../components/formHelp';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';

const RPM_LIMIT_MAX = 1_000_000;
const TPM_LIMIT_MAX = 1_000_000_000;

export interface TenantRateLimitFormValues {
  tenant_id: string;
  alias_id?: string | null;
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

interface TenantRateLimitFormModalProps {
  open: boolean;
  record: TenantRateLimitRecord | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: TenantRateLimitFormValues) => Promise<void>;
}

export function TenantRateLimitFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: TenantRateLimitFormModalProps) {
  const [form] = Form.useForm<TenantRateLimitFormValues>();
  const isEdit = record !== null;

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'rate-limit-options'],
    queryFn: fetchAllTenants,
    enabled: open
  });
  const modelsQuery = useQuery({
    queryKey: ['model-aliases', 'rate-limit-options'],
    queryFn: fetchAllModelAliases,
    enabled: open
  });

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      tenant_id: record?.tenant_id,
      alias_id: record?.alias_id ?? undefined,
      rpm_limit: record?.rpm_limit ?? null,
      tpm_limit: record?.tpm_limit ?? null
    });
  }, [form, open, record]);

  return (
    <Modal
      open={open}
      width={620}
      title={isEdit ? '编辑租户限流' : '新建租户限流'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <OptionsTruncatedHint
        truncated={
          (tenantsQuery.data?.truncated ?? false) ||
          (modelsQuery.data?.truncated ?? false)
        }
      />
      <Form
        key={record?.id ?? 'create-tenant-rate-limit'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          tenant_id: record?.tenant_id,
          alias_id: record?.alias_id ?? undefined,
          rpm_limit: record?.rpm_limit ?? null,
          tpm_limit: record?.tpm_limit ?? null
        }}
        onFinish={(values) => {
          if (
            (values.rpm_limit === null || values.rpm_limit === undefined) &&
            (values.tpm_limit === null || values.tpm_limit === undefined)
          ) {
            form.setFields([
              { name: 'rpm_limit', errors: ['RPM 与 TPM 至少填写一项'] }
            ]);
            return;
          }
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
            aria-label="租户限流租户"
            loading={tenantsQuery.isLoading}
            options={(tenantsQuery.data?.items ?? []).map((tenant) => ({
              value: tenant.id,
              label: tenant.name
            }))}
            placeholder="选择租户"
          />
        </Form.Item>
        <Form.Item
          label="模型（可选）"
          name="alias_id"
          tooltip={formHelp(
            '不选表示租户级限流，对租户下全部模型聚合生效；选择后仅对该租户+模型生效，其他模型走平台统一配置',
            420
          )}
        >
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            aria-label="租户限流模型"
            loading={modelsQuery.isLoading}
            options={(modelsQuery.data?.items ?? []).map((model) => ({
              value: model.id,
              label: model.name
            }))}
            placeholder="不选表示租户级"
          />
        </Form.Item>
        <Form.Item
          label="RPM 限额（次/分钟）"
          name="rpm_limit"
          rules={[
            {
              type: 'integer',
              min: 1,
              max: RPM_LIMIT_MAX,
              message: 'RPM 限额必须为 1~1000000 的整数'
            }
          ]}
        >
          <InputNumber
            min={1}
            max={RPM_LIMIT_MAX}
            precision={0}
            style={{ width: '100%' }}
            placeholder="不限制"
            aria-label="租户限流 RPM 限额"
          />
        </Form.Item>
        <Form.Item
          label="TPM 限额（Token/分钟）"
          name="tpm_limit"
          rules={[
            {
              type: 'integer',
              min: 1,
              max: TPM_LIMIT_MAX,
              message: 'TPM 限额必须为 1~1000000000 的整数'
            }
          ]}
        >
          <InputNumber
            min={1}
            max={TPM_LIMIT_MAX}
            precision={0}
            style={{ width: '100%' }}
            placeholder="不限制"
            aria-label="租户限流 TPM 限额"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
