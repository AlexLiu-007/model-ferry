import { Form, Input, Modal, Select } from 'antd';
import type { GroupSummary } from '../../api/groups';
import type { TenantRecord } from '../../api/tenants';
import { formatMultiplier } from '../models/constants';

export interface TenantFormValues {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
  remark?: string;
  group_id?: string | null;
}

interface TenantFormModalProps {
  open: boolean;
  record: TenantRecord | null;
  groups: GroupSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: TenantFormValues) => Promise<void>;
}

export function TenantFormModal({
  open,
  record,
  groups,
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
    group_id: record?.group_id ?? undefined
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
          label="分组"
          name="group_id"
          extra="留空表示默认（1.0× 倍率）"
        >
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            aria-label="租户分组"
            placeholder="默认（1.0×）"
            options={groups.map((group) => ({
              label: `${group.name}（${formatMultiplier(group.multiplier_bp)}）`,
              value: group.id
            }))}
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
