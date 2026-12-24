import { Form, Input, Modal } from 'antd';
import type {
  CreateTenantInput,
  TenantRecord,
  UpdateTenantInput
} from '../../api/tenants';

export interface TenantFormValues {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
}

interface TenantFormModalProps {
  mode: 'create' | 'edit';
  open: boolean;
  record: TenantRecord | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (
    values: TenantFormValues
  ) => Promise<CreateTenantInput | UpdateTenantInput | void>;
}

export function TenantFormModal({
  mode,
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: TenantFormModalProps) {
  const [form] = Form.useForm<TenantFormValues>();
  const isCreate = mode === 'create';
  const initialValues = isCreate
    ? {}
    : {
        name: record?.name ?? '',
        slug: record?.slug ?? '',
        contact_email: record?.contact_email ?? '',
        contact_phone: record?.contact_phone ?? '',
        remark: record?.remark ?? ''
      };

  return (
    <Modal
      open={open}
      title={isCreate ? '新建租户' : '编辑租户'}
      okText={isCreate ? '创建租户' : '保存修改'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={isCreate ? 'create' : (record?.id ?? 'edit')}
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
