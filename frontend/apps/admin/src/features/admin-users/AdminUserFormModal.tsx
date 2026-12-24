import { Form, Input, Modal, Select } from 'antd';
import type {
  AdminRole,
  AdminUserRecord,
  CreateAdminUserInput,
  UpdateAdminUserInput
} from '../../api/admin-users';
import { ROLE_OPTIONS } from './constants';

export interface AdminUserFormValues {
  username?: string;
  email: string;
  display_name: string;
  password?: string;
  role: AdminRole;
}

interface AdminUserFormModalProps {
  mode: 'create' | 'edit';
  open: boolean;
  record: AdminUserRecord | null;
  isSelf: boolean;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (
    values: AdminUserFormValues
  ) => Promise<CreateAdminUserInput | UpdateAdminUserInput | void>;
}

export function AdminUserFormModal({
  mode,
  open,
  record,
  isSelf,
  submitting,
  onCancel,
  onSubmit
}: AdminUserFormModalProps) {
  const [form] = Form.useForm<AdminUserFormValues>();
  const isCreate = mode === 'create';
  const initialValues = isCreate
    ? { role: undefined }
    : {
        display_name: record?.display_name ?? '',
        email: record?.email ?? '',
        role: record?.role
      };

  return (
    <Modal
      open={open}
      title={isCreate ? '新增管理员' : '编辑管理员'}
      okText={isCreate ? '创建管理员' : '保存修改'}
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
            label="用户名"
            name="username"
            rules={[
              { required: true, message: '请输入用户名' },
              { min: 3, max: 64, message: '用户名长度需为 3-64 位' },
              {
                pattern: /^[A-Za-z0-9._-]+$/,
                message: '用户名仅支持字母、数字、点、下划线和短横线'
              }
            ]}
          >
            <Input maxLength={64} autoComplete="off" placeholder="3-64 位" />
          </Form.Item>
        )}
        <Form.Item
          label="邮箱"
          name="email"
          rules={[
            { required: true, message: '请输入邮箱' },
            { pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' }
          ]}
        >
          <Input autoComplete="off" placeholder="name@example.com" />
        </Form.Item>
        <Form.Item
          label="显示名称"
          name="display_name"
          rules={[
            {
              required: true,
              whitespace: true,
              message: '请输入显示名称'
            },
            { max: 64, message: '显示名称不能超过 64 个字符' }
          ]}
        >
          <Input maxLength={64} autoComplete="off" />
        </Form.Item>
        {isCreate && (
          <Form.Item
            label="初始密码"
            name="password"
            rules={[
              { required: true, message: '请输入初始密码' },
              { min: 8, message: '密码至少 8 位' }
            ]}
          >
            <Input.Password autoComplete="new-password" />
          </Form.Item>
        )}
        <Form.Item
          label="角色"
          name="role"
          rules={[{ required: true, message: '请选择角色' }]}
        >
          <Select
            options={ROLE_OPTIONS}
            placeholder="请选择角色"
            disabled={!isCreate && isSelf}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
