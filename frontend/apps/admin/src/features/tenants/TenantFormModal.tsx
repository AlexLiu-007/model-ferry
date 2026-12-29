import { Form, Input, InputNumber, Modal } from 'antd';
import type { TenantRecord } from '../../api/tenants';

export interface TenantFormValues {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
  rpm_limit?: number | null;
  tpm_limit?: number | null;
}

interface TenantFormModalProps {
  open: boolean;
  record: TenantRecord | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: TenantFormValues) => Promise<void>;
}

export function TenantFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: TenantFormModalProps) {
  const [form] = Form.useForm<TenantFormValues>();
  const initialValues = {
    name: record?.name ?? '',
    slug: record?.slug ?? '',
    contact_email: record?.contact_email ?? '',
    contact_phone: record?.contact_phone ?? '',
    remark: record?.remark ?? '',
    rpm_limit: record?.rpm_limit ?? null,
    tpm_limit: record?.tpm_limit ?? null
  };

  return (
    <Modal
      open={open}
      title="编辑租户"
      okText="保存修改"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'edit'}
        form={form}
        layout="vertical"
        initialValues={initialValues}
        onFinish={(values) => {
          void onSubmit(values);
        }}
        preserve={false}
        requiredMark={false}
      >
        <Form.Item
          label="租户名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入租户名称' },
            { max: 64, message: '租户名称不能超过 64 个字符' }
          ]}
        >
          <Input maxLength={64} autoComplete="off" placeholder="1-64 个字符" />
        </Form.Item>
        <Form.Item
          label="Slug"
          name="slug"
          rules={[
            { required: true, message: '请输入 Slug' },
            { min: 2, max: 32, message: 'Slug 长度需为 2-32 位' },
            {
              pattern: /^[a-z0-9][a-z0-9-]*[a-z0-9]$/,
              message: '仅支持小写字母、数字与短横线，且需以字母或数字开头结尾'
            }
          ]}
        >
          <Input maxLength={32} autoComplete="off" placeholder="如 acme-corp" />
        </Form.Item>
        <Form.Item
          label="联系邮箱"
          name="contact_email"
          rules={[{ pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' }]}
        >
          <Input autoComplete="off" placeholder="可选" />
        </Form.Item>
        <Form.Item
          label="联系电话"
          name="contact_phone"
          rules={[{ max: 32, message: '联系电话不能超过 32 个字符' }]}
        >
          <Input maxLength={32} autoComplete="off" placeholder="可选" />
        </Form.Item>
        <Form.Item
          label="租户 RPM 限额（次/分钟）"
          name="rpm_limit"
          extra="留空表示租户层不额外限制；统计该租户下所有 Key 的聚合请求数"
          rules={[
            {
              type: 'integer',
              min: 1,
              max: 1_000_000,
              message: 'RPM 限额必须为 1~1000000 的整数'
            }
          ]}
        >
          <InputNumber
            min={1}
            max={1_000_000}
            precision={0}
            style={{ width: '100%' }}
            placeholder="不限额"
            aria-label="租户 RPM 限额"
          />
        </Form.Item>
        <Form.Item
          label="租户 TPM 限额（Token/分钟）"
          name="tpm_limit"
          extra="留空表示租户层不额外限制；统计该租户下所有 Key 的聚合 Token 数"
          rules={[
            {
              type: 'integer',
              min: 1,
              max: 1_000_000_000,
              message: 'TPM 限额必须为 1~1000000000 的整数'
            }
          ]}
        >
          <InputNumber
            min={1}
            max={1_000_000_000}
            precision={0}
            style={{ width: '100%' }}
            placeholder="不限额"
            aria-label="租户 TPM 限额"
          />
        </Form.Item>
        <Form.Item
          label="备注"
          name="remark"
          rules={[{ max: 500, message: '备注不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} />
        </Form.Item>
      </Form>
    </Modal>
  );
}
