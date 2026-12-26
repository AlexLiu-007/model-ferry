import { Form, Input, Modal, Select } from 'antd';
import type { BillingItemSummary } from '../../api/billingItems';
import type {
  UsageMappingStatus,
  UsageMappingSummary
} from '../../api/usageMappings';
import { STATUS_OPTIONS } from './constants';

export interface UsageMappingFormValues {
  item_code: string;
  configText: string;
  status: UsageMappingStatus;
}

interface UsageMappingFormModalProps {
  open: boolean;
  record: UsageMappingSummary | null;
  billingItems: BillingItemSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: UsageMappingFormValues, config: unknown) => Promise<void>;
}

export const formatMappingConfigText = (config: unknown): string => {
  if (typeof config === 'string') {
    return config;
  }
  return JSON.stringify(config ?? {}, null, 2);
};

export const parseMappingConfigText = (
  text: string
): { ok: true; value: unknown } | { ok: false; message: string } => {
  const trimmed = text.trim();
  if (!trimmed) {
    return { ok: false, message: '请输入映射配置' };
  }
  if (trimmed.startsWith('{') || trimmed.startsWith('"')) {
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (typeof parsed === 'string') {
        return parsed.trim()
          ? { ok: true, value: parsed.trim() }
          : { ok: false, message: '简写路径不能为空' };
      }
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        return { ok: true, value: parsed };
      }
      return { ok: false, message: '映射配置需为 JSON 对象或路径字符串' };
    } catch {
      return { ok: false, message: '映射配置 JSON 格式不正确' };
    }
  }
  if (!/^[A-Za-z_][A-Za-z0-9_.]*$/.test(trimmed)) {
    return {
      ok: false,
      message: '简写路径格式不正确（如 usage.generated_images）'
    };
  }
  return { ok: true, value: trimmed };
};

export function UsageMappingFormModal({
  open,
  record,
  billingItems,
  submitting,
  onCancel,
  onSubmit
}: UsageMappingFormModalProps) {
  const [form] = Form.useForm<UsageMappingFormValues>();
  const isEdit = record !== null;
  const itemOptions = billingItems.map((item) => ({
    label: `${item.code}（${item.name}）`,
    value: item.code
  }));
  if (record && !itemOptions.some((option) => option.value === record.item_code)) {
    itemOptions.unshift({ label: record.item_code, value: record.item_code });
  }

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑用量字段映射' : '新增用量字段映射'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      width={640}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-usage-mapping'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          item_code: record?.item_code ?? undefined,
          configText: record ? formatMappingConfigText(record.config) : '',
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          const parsed = parseMappingConfigText(values.configText);
          if (!parsed.ok) {
            return;
          }
          void onSubmit(values, parsed.value);
        }}
      >
        <Form.Item
          label="计量项"
          name="item_code"
          rules={[{ required: true, message: '请选择计量项' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            disabled={isEdit}
            options={itemOptions}
            aria-label="映射计量项"
            placeholder="选择计量项"
          />
        </Form.Item>
        <Form.Item
          label="映射配置"
          name="configText"
          extra='支持两种写法：简写路径（单路径字符串，如 usage.generated_images）或完整 JSON 对象（如 {"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}）'
          rules={[
            { required: true, message: '请输入映射配置' },
            {
              validator: (_, value: string | undefined) => {
                const parsed = parseMappingConfigText(value ?? '');
                return parsed.ok
                  ? Promise.resolve()
                  : Promise.reject(new Error(parsed.message));
              }
            }
          ]}
        >
          <Input.TextArea
            rows={8}
            aria-label="映射配置"
            placeholder='简写：usage.generated_images；完整 JSON：{"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}'
          />
        </Form.Item>
        <Form.Item label="状态" name="status">
          <Select options={STATUS_OPTIONS} aria-label="映射状态" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
