import { DatePicker, Form, Input, InputNumber, Modal, Select } from 'antd';
import dayjs, { type Dayjs } from 'dayjs';
import type { ChannelKeySummary, ChannelStatus } from '../../api/channels';
import { formHelp } from '../../components/formHelp';
import { STATUS_OPTIONS } from './constants';

export interface ChannelKeyFormValues {
  label: string;
  secret?: string;
  weight: number;
  status: ChannelStatus;
  expires_at?: Dayjs | null;
}

interface ChannelKeyFormModalProps {
  open: boolean;
  record: ChannelKeySummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ChannelKeyFormValues) => Promise<void>;
}

export function ChannelKeyFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: ChannelKeyFormModalProps) {
  const [form] = Form.useForm<ChannelKeyFormValues>();
  const isEdit = record !== null;

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑密钥' : '新建密钥'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-key'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          label: record?.label ?? '',
          secret: '',
          weight: record?.weight ?? 1,
          status: record?.status ?? 'active',
          expires_at: record?.expires_at ? dayjs(record.expires_at) : null
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="标签"
          name="label"
          rules={[
            { required: true, whitespace: true, message: '请输入标签' },
            { max: 64, message: '标签不能超过 64 个字符' }
          ]}
        >
          <Input
            maxLength={64}
            autoComplete="off"
            aria-label="密钥标签"
            placeholder="1-64 个字符"
          />
        </Form.Item>
        <Form.Item
          label={isEdit ? '新密钥（留空则不轮换）' : '密钥'}
          name="secret"
          rules={[
            {
              validator: (_, value: string | undefined) => {
                const secret = value ?? '';
                if (!isEdit && secret.length === 0) {
                  return Promise.reject(new Error('请输入密钥'));
                }
                if (
                  secret.length > 0 &&
                  (secret.length < 8 || secret.length > 16384)
                ) {
                  return Promise.reject(new Error('密钥长度需为 8-16384 个字符'));
                }
                return Promise.resolve();
              }
            }
          ]}
          tooltip={formHelp(
            isEdit
              ? '留空则保持原密钥不变，填写后立即轮换。Service Account 认证可粘贴完整 Service Account JSON 或 PEM 私钥。'
              : '密钥仅加密存储，保存后不再回显。Service Account 认证请粘贴完整 Service Account JSON（含 client_email/private_key）或 PEM 私钥。',
            460
          )}
        >
          <Input.TextArea
            autoComplete="new-password"
            autoSize={{ minRows: 2, maxRows: 8 }}
            spellCheck={false}
            aria-label="密钥"
            placeholder={
              isEdit
                ? '留空不轮换'
                : '8-16384 个字符；Service Account 可粘贴完整 JSON'
            }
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
            aria-label="密钥权重"
            placeholder="0-1000"
          />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="密钥状态" />
        </Form.Item>
        <Form.Item label="过期时间（可选）" name="expires_at">
          <DatePicker
            showTime
            style={{ width: '100%' }}
            aria-label="密钥过期时间"
            placeholder="不设置过期时间"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
