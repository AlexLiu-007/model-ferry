import { Button, Form, Input, InputNumber, Modal, Select } from 'antd';
import type { ChannelStatus, ChannelSummary } from '../../api/channels';
import type { ProviderSummary } from '../../api/providers';
import { AuthConfigFields } from './AuthConfigFields';
import {
  authConfigToFormValues,
  STATUS_OPTIONS,
  type AuthConfigFormValues
} from './constants';

export interface ChannelFormValues extends AuthConfigFormValues {
  provider_id: string;
  name: string;
  base_url: string;
  weight: number;
  status: ChannelStatus;
  remark?: string;
  initial_secret?: string;
}

interface ChannelFormModalProps {
  open: boolean;
  record: ChannelSummary | null;
  providers: ProviderSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ChannelFormValues) => Promise<void>;
}

export function ChannelFormModal({
  open,
  record,
  providers,
  submitting,
  onCancel,
  onSubmit
}: ChannelFormModalProps) {
  const [form] = Form.useForm<ChannelFormValues>();
  const isEdit = record !== null;
  const selectedProviderId = Form.useWatch('provider_id', form);
  const selectedProvider = providers.find(
    (provider) => provider.id === selectedProviderId
  );
  const providerOptions = providers.map((provider) => ({
    label: `${provider.name}（${provider.code}）`,
    value: provider.id
  }));

  const handleProviderChange = (providerId: string) => {
    if (isEdit) {
      return;
    }
    const provider = providers.find((item) => item.id === providerId);
    if (provider) {
      form.setFieldsValue(authConfigToFormValues(provider.auth_config));
    }
  };

  const resetToProviderDefault = () => {
    if (selectedProvider) {
      form.setFieldsValue(authConfigToFormValues(selectedProvider.auth_config));
    }
  };

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑渠道' : '新建渠道'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-channel'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          provider_id: record?.provider_id ?? undefined,
          name: record?.name ?? '',
          base_url: record?.base_url ?? '',
          weight: record?.weight ?? 1,
          status: record?.status ?? 'active',
          remark: record?.remark ?? '',
          initial_secret: '',
          ...authConfigToFormValues(record?.auth_config)
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="供应商"
          name="provider_id"
          rules={[{ required: true, message: '请选择供应商' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            options={providerOptions}
            aria-label="渠道供应商"
            placeholder="选择供应商"
            onChange={handleProviderChange}
          />
        </Form.Item>
        <Form.Item
          label="渠道名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入渠道名称' },
            { max: 64, message: '渠道名称不能超过 64 个字符' }
          ]}
        >
          <Input
            maxLength={64}
            autoComplete="off"
            aria-label="渠道名称"
            placeholder="1-64 个字符"
          />
        </Form.Item>
        <Form.Item
          label="Base URL"
          name="base_url"
          extra="请填写到 /v1 结束的上游地址，例如 https://api.openai.com/v1"
          rules={[
            { required: true, whitespace: true, message: '请输入 Base URL' },
            { max: 255, message: 'Base URL 不能超过 255 个字符' },
            {
              pattern: /^https?:\/\/\S+$/,
              message: '请输入 http:// 或 https:// 开头的地址'
            }
          ]}
        >
          <Input
            maxLength={255}
            autoComplete="off"
            aria-label="Base URL"
            placeholder="https://api.openai.com/v1"
          />
        </Form.Item>
        <Form.Item
          label="权重"
          name="weight"
          rules={[
            { required: true, message: '请输入权重' },
            {
              type: 'number',
              min: 0,
              max: 1000,
              message: '权重需在 0 到 1000 之间'
            }
          ]}
        >
          <InputNumber
            precision={0}
            style={{ width: '100%' }}
            aria-label="渠道权重"
            placeholder="0-1000"
          />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="渠道状态" />
        </Form.Item>
        <Form.Item
          label="备注"
          name="remark"
          rules={[{ max: 500, message: '备注不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} aria-label="渠道备注" />
        </Form.Item>
        <AuthConfigFields />
        <div style={{ marginBottom: 16 }}>
          <Button
            onClick={resetToProviderDefault}
            disabled={!selectedProvider}
          >
            重置为供应商默认
          </Button>
        </div>
        {!isEdit && (
          <Form.Item
            label="首个密钥"
            name="initial_secret"
            rules={[
              {
                validator: async (_rule, value) => {
                  const secret = typeof value === 'string' ? value : '';
                  if (secret.length === 0) {
                    return;
                  }
                  if (secret.trim().length === 0) {
                    throw new Error('首个密钥不能为空');
                  }
                  if (secret.length < 8 || secret.length > 512) {
                    throw new Error('首个密钥长度需在 8 到 512 位之间');
                  }
                }
              }
            ]}
          >
            <Input.Password
              maxLength={512}
              autoComplete="new-password"
              aria-label="首个密钥"
              placeholder="可选，8-512 位，创建后仅显示末 4 位"
            />
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}
