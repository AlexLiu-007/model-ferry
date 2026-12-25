import { Form, Modal } from 'antd';
import type { ChannelSummary } from '../../api/channels';
import { AuthConfigFields } from './AuthConfigFields';
import {
  authConfigToFormValues,
  DEFAULT_AUTH_FORM_VALUES,
  type AuthConfigFormValues
} from './constants';

interface ChannelAuthConfigModalProps {
  open: boolean;
  record: ChannelSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: AuthConfigFormValues) => Promise<void>;
}

const initialAuthValues = (
  record: ChannelSummary | null
): AuthConfigFormValues => {
  const config = record?.auth_config;
  if (!config || config.auth_type === 'none') {
    return {
      ...DEFAULT_AUTH_FORM_VALUES,
      extra_headers: DEFAULT_AUTH_FORM_VALUES.extra_headers?.map((item) => ({
        ...item
      }))
    };
  }
  return authConfigToFormValues(config);
};

export function ChannelAuthConfigModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: ChannelAuthConfigModalProps) {
  const [form] = Form.useForm<AuthConfigFormValues>();

  return (
    <Modal
      open={open}
      title={record ? `认证配置 - ${record.name}` : '认证配置'}
      okText="保存"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'channel-auth-config'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={initialAuthValues(record)}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <AuthConfigFields />
      </Form>
    </Modal>
  );
}
