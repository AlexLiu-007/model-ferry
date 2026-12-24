import { Form, Input, Modal } from 'antd';

export interface ResetPasswordFormValues {
  new_password: string;
  confirm_password: string;
}

interface ResetPasswordModalProps {
  open: boolean;
  username?: string;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (newPassword: string) => Promise<void>;
}

export function ResetPasswordModal({
  open,
  username,
  submitting,
  onCancel,
  onSubmit
}: ResetPasswordModalProps) {
  const [form] = Form.useForm<ResetPasswordFormValues>();

  return (
    <Modal
      open={open}
      title="重置密码"
      okText="确认重置"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        onFinish={(values) => {
          void onSubmit(values.new_password);
        }}
      >
        <p>将为 {username ?? '该管理员'} 重置密码。</p>
        <Form.Item
          label="新密码"
          name="new_password"
          rules={[
            { required: true, message: '请输入新密码' },
            { min: 8, message: '密码至少 8 位' }
          ]}
        >
          <Input.Password autoComplete="new-password" />
        </Form.Item>
        <Form.Item
          label="确认新密码"
          name="confirm_password"
          dependencies={['new_password']}
          rules={[
            { required: true, message: '请再次输入新密码' },
            ({ getFieldValue }) => ({
              validator(_, value) {
                if (!value || getFieldValue('new_password') === value) {
                  return Promise.resolve();
                }
                return Promise.reject(new Error('两次输入的密码不一致'));
              }
            })
          ]}
        >
          <Input.Password autoComplete="new-password" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
