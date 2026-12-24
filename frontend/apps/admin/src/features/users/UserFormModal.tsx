import { Form, Input, Modal, Select } from 'antd';
import type {
  CreateUserInput,
  UpdateUserInput,
  UserRecord
} from '../../api/users';

export interface UserFormValues {
  tenant_id?: string;
  email: string;
  display_name: string;
}

interface TenantOption {
  label: string;
  value: string;
}

interface UserFormModalProps {
  mode: 'create' | 'edit';
  open: boolean;
  record: UserRecord | null;
  tenantOptions: TenantOption[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (
    values: UserFormValues
  ) => Promise<CreateUserInput | UpdateUserInput | void>;
}

export function UserFormModal({
  mode,
  open,
  record,
  tenantOptions,
  submitting,
  onCancel,
  onSubmit
}: UserFormModalProps) {
  const [form] = Form.useForm<UserFormValues>();
  const isCreate = mode === 'create';
  const initialValues = isCreate
    ? {}
    : {
        email: record?.email ?? '',
        display_name: record?.display_name ?? ''
      };

  return (
    <Modal
      open={open}
      title={isCreate ? '新建用户' : '编辑用户'}
      okText={isCreate ? '创建用户' : '保存修改'}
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
        {isCreate && (
          <Form.Item
            label="所属租户"
            name="tenant_id"
            rules={[{ required: true, message: '请选择所属租户' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              options={tenantOptions}
              placeholder="请选择租户"
            />
          </Form.Item>
        )}
        <Form.Item
          label="邮箱"
          name="email"
          rules={[
            { required: true, message: '请输入邮箱' },
            { pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' },
            { max: 254, message: '邮箱不能超过 254 个字符' }
          ]}
        >
          <Input maxLength={254} autoComplete="off" placeholder="name@example.com" />
        </Form.Item>
        <Form.Item
          label="显示名称"
          name="display_name"
          rules={[
            { required: true, whitespace: true, message: '请输入显示名称' },
            { max: 64, message: '显示名称不能超过 64 个字符' }
          ]}
        >
          <Input maxLength={64} autoComplete="off" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
