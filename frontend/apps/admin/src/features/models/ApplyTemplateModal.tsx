import { Form, Modal, Radio, Select } from 'antd';
import { useEffect } from 'react';
import type { ModelAliasSummary } from '../../api/models';
import type { UsageMappingTemplate } from '../../api/usageMappings';
import { protocolLabel } from '../../utils/protocols';

export interface ApplyTemplateFormValues {
  protocol_code: string;
  scope: 'protocol' | 'alias';
  scope_id?: string;
}

interface ApplyTemplateModalProps {
  open: boolean;
  templates: UsageMappingTemplate[];
  aliases: ModelAliasSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ApplyTemplateFormValues) => Promise<void>;
}

export function ApplyTemplateModal({
  open,
  templates,
  aliases,
  submitting,
  onCancel,
  onSubmit
}: ApplyTemplateModalProps) {
  const [form] = Form.useForm<ApplyTemplateFormValues>();
  const watchedScope = Form.useWatch('scope', form);
  const scope: 'protocol' | 'alias' =
    watchedScope === 'alias' ? 'alias' : 'protocol';

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue({ scope: 'protocol' });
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
        initialValues={{ scope: 'protocol' }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="协议模板"
          name="protocol_code"
          rules={[{ required: true, message: '请选择协议模板' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            aria-label="模板协议"
            placeholder="选择内置协议模板"
            options={templates.map((template) => ({
              label: `${template.label ?? protocolLabel(template.protocol_code)}（${template.protocol_code}，${template.items.length} 项）`,
              value: template.protocol_code
            }))}
          />
        </Form.Item>
        <Form.Item label="目标作用域" name="scope">
          <Radio.Group
            aria-label="模板作用域"
            onChange={() => form.setFieldValue('scope_id', undefined)}
            options={[
              { label: '协议模板', value: 'protocol' },
              { label: '模型别名覆盖', value: 'alias' }
            ]}
          />
        </Form.Item>
        {scope === 'alias' && (
          <Form.Item
            label="目标模型别名"
            name="scope_id"
            rules={[{ required: true, message: '请选择目标模型别名' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              aria-label="模板目标对象"
              placeholder="选择模型别名"
              options={aliases.map((alias) => ({
                label: alias.name,
                value: alias.id
              }))}
            />
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}
