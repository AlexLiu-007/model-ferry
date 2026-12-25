import { Form, Input, Modal, Select } from 'antd';
import type { ProviderStatus, ProviderSummary } from '../../api/providers';
import { AuthConfigFields } from './AuthConfigFields';
import {
  authConfigToFormValues,
  STATUS_OPTIONS,
  type AuthConfigFormValues
} from './constants';

export interface ProviderFormValues extends AuthConfigFormValues {
  code: string;
  name: string;
  status: ProviderStatus;
  remark?: string;
  preset?: string;
}

interface ProviderFormModalProps {
  open: boolean;
  record: ProviderSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ProviderFormValues) => Promise<void>;
}

export function ProviderFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: ProviderFormModalProps) {
  const [form] = Form.useForm<ProviderFormValues>();
  const isEdit = record !== null;

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑供应商' : '新建供应商'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-provider'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          code: record?.code ?? '',
          name: record?.name ?? '',
          status: record?.status ?? 'active',
          remark: record?.remark ?? '',
          preset: 'custom',
          ...authConfigToFormValues(record?.auth_config)
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="供应商标识（code）"
          name="code"
          rules={[
            { required: true, message: '请输入供应商标识' },
            {
              pattern: /^[a-z0-9][a-z0-9-]{1,31}$/,
              message: '仅支持 2-32 位小写字母、数字或短横线，且以字母或数字开头'
            }
          ]}
        >
          <Input
            maxLength={32}
            disabled={isEdit}
            autoComplete="off"
            aria-label="供应商标识"
            placeholder="如 openai"
          />
        </Form.Item>
        <Form.Item
          label="显示名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入显示名称' },
            { max: 64, message: '显示名称不能超过 64 个字符' }
          ]}
        >
          <Input
            maxLength={64}
            autoComplete="off"
            aria-label="供应商名称"
            placeholder="1-64 个字符"
          />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="供应商状态" />
        </Form.Item>
        <Form.Item
          label="备注"
          name="remark"
          rules={[{ max: 500, message: '备注不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} aria-label="供应商备注" />
        </Form.Item>
        <AuthConfigFields showPreset sectionTitle="默认认证配置" />
      </Form>
    </Modal>
  );
}
