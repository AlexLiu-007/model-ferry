import {
  Button,
  Form,
  Input,
  InputNumber,
  Modal,
  Select
} from 'antd';
import { useEffect } from 'react';
import type { ChannelStatus, ChannelSummary } from '../../api/channels';
import { formHelp } from '../../components/formHelp';
import { PROTOCOL_OPTIONS } from '../../utils/protocols';
import { MULTIPLIER_MAX, MULTIPLIER_MIN } from '../models/constants';
import {
  protocolBaseUrlsToRows,
  STATUS_OPTIONS,
  type ProtocolBaseUrlRow
} from './constants';

export interface ChannelFormValues {
  name: string;
  base_url: string;
  protocol_base_urls: ProtocolBaseUrlRow[];
  cost_discount: number;
  status: ChannelStatus;
  remark?: string;
  initial_secret?: string;
}

const BASE_URL_HELP = [
  'OpenAI/Anthropic：填到版本前缀（如 https://api.openai.com/v1）',
  'Gemini AI Studio：https://generativelanguage.googleapis.com（或 /v1beta）',
  'Vertex AI：https://{location}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}（或 /publishers/google/models）'
].join('\n');

const PROTOCOL_BASE_URL_HELP = [
  '默认留空使用 Base URL；可按协议覆盖前缀，例如：',
  'DeepSeek Anthropic（anthropic_messages）：https://api.deepseek.com/anthropic',
  'Vertex AI Gemini（gemini_generate_content）：https://us-central1-aiplatform.googleapis.com/v1/projects/{project}/locations/us-central1'
].join('\n');

const COST_DISCOUNT_HELP =
  '渠道采购成本折扣，例如 5 折填 0.5；仅影响上游成本与毛利，不影响租户售价';

const uniqueProtocolRule = {
  validator: async (_rule: unknown, rows: ProtocolBaseUrlRow[] | undefined) => {
    const codes = (rows ?? [])
      .map((row) => String(row?.protocol_code ?? '').trim())
      .filter(Boolean);
    if (new Set(codes).size !== codes.length) {
      throw new Error('同一协议只能配置一个 Base URL');
    }
  }
};

interface ChannelFormModalProps {
  open: boolean;
  record: ChannelSummary | null;
  submitting: boolean;
  canManageCostDiscount?: boolean;
  onCancel: () => void;
  onSubmit: (values: ChannelFormValues) => Promise<void>;
}

export function ChannelFormModal({
  open,
  record,
  submitting,
  canManageCostDiscount = true,
  onCancel,
  onSubmit
}: ChannelFormModalProps) {
  const [form] = Form.useForm<ChannelFormValues>();
  const isEdit = record !== null;

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      name: record?.name ?? '',
      base_url: record?.base_url ?? '',
      protocol_base_urls: protocolBaseUrlsToRows(record?.protocol_base_urls),
      cost_discount: (record?.cost_discount_bp ?? 10000) / 10000,
      status: record?.status ?? 'active',
      remark: record?.remark ?? '',
      initial_secret: ''
    });
  }, [form, open, record]);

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
          name: record?.name ?? '',
          base_url: record?.base_url ?? '',
          protocol_base_urls: protocolBaseUrlsToRows(record?.protocol_base_urls),
          cost_discount: (record?.cost_discount_bp ?? 10000) / 10000,
          status: record?.status ?? 'active',
          remark: record?.remark ?? '',
          initial_secret: ''
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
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
          tooltip={formHelp(BASE_URL_HELP, 480)}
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
          label="各协议 Base URL（可选覆盖）"
          tooltip={formHelp(PROTOCOL_BASE_URL_HELP, 480)}
        >
          <Form.List name="protocol_base_urls" rules={[uniqueProtocolRule]}>
            {(fields, { add, remove }, { errors }) => (
              <>
                {fields.map((field) => (
                  <div
                    key={field.key}
                    style={{ display: 'flex', gap: 8, alignItems: 'flex-start' }}
                  >
                    <Form.Item
                      preserve
                      name={[field.name, 'protocol_code']}
                      rules={[{ required: true, message: '请选择协议' }]}
                      style={{ flex: 1, marginBottom: 8 }}
                    >
                      <Select
                        showSearch
                        optionFilterProp="label"
                        options={PROTOCOL_OPTIONS}
                        aria-label={`协议 Base URL 协议 ${field.name + 1}`}
                        placeholder="选择协议"
                      />
                    </Form.Item>
                    <Form.Item
                      preserve
                      name={[field.name, 'base_url']}
                      rules={[
                        { required: true, whitespace: true, message: '请输入 Base URL' },
                        { max: 255, message: 'Base URL 不能超过 255 个字符' },
                        {
                          pattern: /^https?:\/\/\S+$/,
                          message: '请输入 http:// 或 https:// 开头的地址'
                        }
                      ]}
                      style={{ flex: 2, marginBottom: 8 }}
                    >
                      <Input
                        maxLength={255}
                        autoComplete="off"
                        aria-label={`协议 Base URL ${field.name + 1}`}
                        placeholder="https://api.deepseek.com/anthropic"
                      />
                    </Form.Item>
                    <Button
                      type="link"
                      danger
                      size="small"
                      aria-label={`删除协议 Base URL ${field.name + 1}`}
                      onClick={() => remove(field.name)}
                    >
                      删除
                    </Button>
                  </div>
                ))}
                <Button
                  type="dashed"
                  block
                  onClick={() => add({ protocol_code: undefined, base_url: '' })}
                >
                  添加协议 Base URL
                </Button>
                <Form.ErrorList errors={errors} />
              </>
            )}
          </Form.List>
        </Form.Item>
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
                  if (secret.length < 8 || secret.length > 16384) {
                    throw new Error('首个密钥长度需在 8 到 16384 位之间');
                  }
                }
              }
            ]}
          >
            <Input.Password
              maxLength={16384}
              autoComplete="new-password"
              aria-label="首个密钥"
              placeholder="可选，8-16384 位，创建后仅显示末 4 位"
            />
          </Form.Item>
        )}
        {canManageCostDiscount && (
        <Form.Item
          label="成本折扣"
          name="cost_discount"
          tooltip={formHelp(COST_DISCOUNT_HELP, 320)}
          rules={[
            { required: true, message: '请输入成本折扣' },
            {
              type: 'number',
              min: MULTIPLIER_MIN,
              max: MULTIPLIER_MAX,
              message: '成本折扣需在 0.0001 到 10.0 之间'
            },
            {
              validator: (_, value: number | undefined) => {
                if (value === undefined || value === null) {
                  return Promise.resolve();
                }
                if (Math.abs(value * 10000 - Math.round(value * 10000)) >= 1e-6) {
                  return Promise.reject(new Error('成本折扣最多 4 位小数'));
                }
                return Promise.resolve();
              }
            }
          ]}
        >
          <InputNumber
            step={0.0001}
            precision={4}
            style={{ width: '100%' }}
            aria-label="渠道成本折扣"
            placeholder="1.0 表示无折扣，0.5 表示 5 折"
          />
        </Form.Item>
        )}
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
      </Form>
    </Modal>
  );
}
