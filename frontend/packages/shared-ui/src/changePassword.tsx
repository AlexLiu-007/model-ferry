import { Form, Input, Modal } from 'antd';

export interface ChangePasswordFormValues {
  current_password: string;
  new_password: string;
  confirm_password: string;
}

export interface ChangePasswordModalProps {
  open: boolean;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (currentPassword: string, newPassword: string) => Promise<void>;
}

export function ChangePasswordModal({
  open,
  submitting,
  onCancel,
  onSubmit
}: ChangePasswordModalProps) {
  const [form] = Form.useForm<ChangePasswordFormValues>();

  return (
    <Modal
      open={open}
      title="修改密码"
      okText="确认修改"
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
          void onSubmit(values.current_password, values.new_password);
        }}
      >
        <Form.Item
          label="当前密码"
          name="current_password"
          rules={[{ required: true, message: '请输入当前密码' }]}
        >
          <Input.Password autoComplete="current-password" />
        </Form.Item>
        <Form.Item
          label="新密码"
          name="new_password"
          rules={[
            { required: true, message: '请输入新密码' },
            { min: 8, message: '密码至少 8 位' },
            ({ getFieldValue }) => ({
              validator(_, value) {
                if (
                  value &&
                  value.length >= 8 &&
                  value === getFieldValue('current_password')
                ) {
                  return Promise.reject(
                    new Error('新密码不能与当前密码相同')
                  );
                }
                return Promise.resolve();
              }
            })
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
