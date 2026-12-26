import { Form, Modal, Radio, Select } from 'antd';
import { useEffect } from 'react';
import type { ModelAliasSummary } from '../../api/models';
import type { ProviderSummary } from '../../api/providers';
import type { UsageMappingTemplate } from '../../api/usageMappings';

export interface ApplyTemplateFormValues {
  provider_code: string;
  scope: 'provider' | 'alias';
  scope_id: string;
}

interface ApplyTemplateModalProps {
  open: boolean;
  templates: UsageMappingTemplate[];
  providers: ProviderSummary[];
  aliases: ModelAliasSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (
    values: ApplyTemplateFormValues
  ) => Promise<void>;
}

export function ApplyTemplateModal({
  open,
  templates,
  providers,
  aliases,
  submitting,
  onCancel,
  onSubmit
}: ApplyTemplateModalProps) {
  const [form] = Form.useForm<ApplyTemplateFormValues>();
  const watchedScope = Form.useWatch('scope', form);
  const scope: 'provider' | 'alias' =
    watchedScope === 'alias' ? 'alias' : 'provider';

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue({ scope: 'provider' });
  }, [form, open]);

  return (
    <Modal
      open={open}
      title="应用内置模板"
      okText="应用模板"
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
        initialValues={{ scope: 'provider' }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="供应商协议模板"
          name="provider_code"
          rules={[{ required: true, message: '请选择模板协议' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            aria-label="模板协议"
            placeholder="选择内置模板"
            options={templates.map((template) => ({
              label: template.provider_name
                ? `${template.provider_code}（${template.provider_name}，${template.items.length} 项）`
                : `${template.provider_code}（${template.items.length} 项）`,
              value: template.provider_code
            }))}
          />
        </Form.Item>
        <Form.Item label="目标作用域" name="scope">
          <Radio.Group
            aria-label="模板作用域"
            onChange={() => form.setFieldValue('scope_id', undefined)}
            options={[
              { label: '供应商', value: 'provider' },
              { label: '模型别名', value: 'alias' }
            ]}
          />
        </Form.Item>
        <Form.Item
          label={scope === 'provider' ? '目标供应商' : '目标模型别名'}
          name="scope_id"
          rules={[{ required: true, message: '请选择目标作用域对象' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            aria-label="模板目标对象"
            placeholder={scope === 'provider' ? '选择供应商' : '选择模型别名'}
            options={
              scope === 'provider'
                ? providers.map((provider) => ({
                    label: `${provider.name}（${provider.code}）`,
                    value: provider.id
                  }))
                : aliases.map((alias) => ({
                    label: alias.name,
                    value: alias.id
                  }))
            }
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
