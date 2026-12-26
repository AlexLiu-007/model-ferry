import { useQuery } from '@tanstack/react-query';
import { Form, Input, Modal, Select } from 'antd';
import { useEffect } from 'react';
import { listProviders } from '../../api/providers';
import type { ModelAliasStatus, ModelAliasSummary } from '../../api/models';
import { MODEL_NAME_PATTERN, STATUS_OPTIONS } from './constants';

export interface ModelAliasFormValues {
  name: string;
  provider_id: string;
  description?: string;
  status: ModelAliasStatus;
}

interface ModelAliasFormModalProps {
  open: boolean;
  record: ModelAliasSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ModelAliasFormValues) => Promise<void>;
}

export function ModelAliasFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: ModelAliasFormModalProps) {
  const [form] = Form.useForm<ModelAliasFormValues>();
  const isEdit = record !== null;

  const providersQuery = useQuery({
    queryKey: ['providers', 'options'],
    queryFn: () => listProviders({ page: 1, pageSize: 100 }),
    enabled: open
  });

  const providerOptions = (providersQuery.data?.items ?? []).map(
    (provider) => ({
      label: `${provider.name}（${provider.code}）`,
      value: provider.id
    })
  );

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      name: record?.name ?? '',
      provider_id: record?.provider_id ?? undefined,
      description: record?.description ?? '',
      status: record?.status ?? 'active'
    });
  }, [form, open, record]);

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑模型别名' : '新建模型别名'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-model-alias'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          name: record?.name ?? '',
          provider_id: record?.provider_id ?? undefined,
          description: record?.description ?? '',
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="模型别名"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入模型别名' },
            { max: 128, message: '模型别名不能超过 128 个字符' },
            {
              pattern: MODEL_NAME_PATTERN,
              message: '模型别名仅支持字母、数字与 . _ : / - 字符'
            }
          ]}
        >
          <Input
            maxLength={128}
            autoComplete="off"
            aria-label="模型别名"
            placeholder="如 gpt-4o"
          />
        </Form.Item>
        <Form.Item
          label="归属方"
          name="provider_id"
          rules={[{ required: true, message: '请选择归属方' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            options={providerOptions}
            loading={providersQuery.isFetching}
            aria-label="归属方"
            placeholder="选择供应商"
          />
        </Form.Item>
        <Form.Item
          label="描述"
          name="description"
          rules={[{ max: 500, message: '描述不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} aria-label="模型描述" />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="模型别名状态" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
