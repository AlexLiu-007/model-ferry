import { useQuery } from '@tanstack/react-query';
import {
  Divider,
  Form,
  Input,
  InputNumber,
  Modal,
  Select,
  Switch,
  Typography
} from 'antd';
import { useEffect } from 'react';
import { listProviders } from '../../api/providers';
import type {
  ModelAliasStatus,
  ModelAliasSummary,
  ModelModality
} from '../../api/models';
import {
  DEFAULT_CAPABILITIES,
  MAX_TOKEN_LIMIT,
  MODALITY_OPTIONS,
  MODEL_NAME_PATTERN,
  STATUS_OPTIONS
} from './constants';

export interface ModelAliasFormValues {
  name: string;
  provider_id: string;
  description?: string;
  status: ModelAliasStatus;
  input_modalities: ModelModality[];
  output_modalities: ModelModality[];
  supports_structured_output: boolean;
  supports_tools: boolean;
  max_context_tokens: number | null;
  max_output_tokens: number | null;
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
      status: record?.status ?? 'active',
      input_modalities:
        record?.input_modalities ?? DEFAULT_CAPABILITIES.input_modalities,
      output_modalities:
        record?.output_modalities ?? DEFAULT_CAPABILITIES.output_modalities,
      supports_structured_output: record?.supports_structured_output ?? false,
      supports_tools: record?.supports_tools ?? false,
      max_context_tokens: record?.max_context_tokens ?? null,
      max_output_tokens: record?.max_output_tokens ?? null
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
          status: record?.status ?? 'active',
          input_modalities:
            record?.input_modalities ?? DEFAULT_CAPABILITIES.input_modalities,
          output_modalities:
            record?.output_modalities ??
            DEFAULT_CAPABILITIES.output_modalities,
          supports_structured_output:
            record?.supports_structured_output ?? false,
          supports_tools: record?.supports_tools ?? false,
          max_context_tokens: record?.max_context_tokens ?? null,
          max_output_tokens: record?.max_output_tokens ?? null
        }}
        onFinish={(values) => {
          void onSubmit({
            ...values,
            input_modalities: values.input_modalities ?? ['text'],
            output_modalities: values.output_modalities ?? ['text'],
            supports_structured_output: Boolean(
              values.supports_structured_output
            ),
            supports_tools: Boolean(values.supports_tools),
            max_context_tokens: values.max_context_tokens ?? null,
            max_output_tokens: values.max_output_tokens ?? null
          });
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
        <Divider orientation="left" plain>
          模型能力
        </Divider>
        <Form.Item
          label="输入模态"
          name="input_modalities"
          extra="可多选，至少选择一种；默认文本"
          rules={[
            {
              validator: (_, value: ModelModality[] | undefined) =>
                (value ?? []).length > 0
                  ? Promise.resolve()
                  : Promise.reject(new Error('请至少选择一种输入模态'))
            }
          ]}
        >
          <Select
            mode="multiple"
            options={MODALITY_OPTIONS}
            aria-label="输入模态"
            placeholder="选择输入模态"
          />
        </Form.Item>
        <Form.Item
          label="输出模态"
          name="output_modalities"
          extra="可多选，至少选择一种；默认文本"
          rules={[
            {
              validator: (_, value: ModelModality[] | undefined) =>
                (value ?? []).length > 0
                  ? Promise.resolve()
                  : Promise.reject(new Error('请至少选择一种输出模态'))
            }
          ]}
        >
          <Select
            mode="multiple"
            options={MODALITY_OPTIONS}
            aria-label="输出模态"
            placeholder="选择输出模态"
          />
        </Form.Item>
        <Form.Item
          label="支持结构化输出"
          name="supports_structured_output"
          valuePropName="checked"
        >
          <Switch aria-label="支持结构化输出" />
        </Form.Item>
        <Form.Item
          label="支持工具"
          name="supports_tools"
          valuePropName="checked"
        >
          <Switch aria-label="支持工具" />
        </Form.Item>
        <Form.Item
          label="最大上下文 tokens"
          name="max_context_tokens"
          extra={`可选正整数，1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')}`}
          rules={[
            {
              validator: (_, value: number | null | undefined) => {
                if (value === null || value === undefined) {
                  return Promise.resolve();
                }
                if (
                  !Number.isInteger(value) ||
                  value <= 0 ||
                  value > MAX_TOKEN_LIMIT
                ) {
                  return Promise.reject(
                    new Error(
                      `最大上下文需为 1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')} 的正整数`
                    )
                  );
                }
                return Promise.resolve();
              }
            }
          ]}
        >
          <InputNumber
            style={{ width: '100%' }}
            precision={0}
            min={1}
            max={MAX_TOKEN_LIMIT}
            aria-label="最大上下文 tokens"
            placeholder="如 128000，可留空"
          />
        </Form.Item>
        <Form.Item
          label="最大输出 tokens"
          name="max_output_tokens"
          dependencies={['max_context_tokens']}
          extra={`可选正整数，1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')}，且不超过最大上下文`}
          rules={[
            ({ getFieldValue }) => ({
              validator: (_, value: number | null | undefined) => {
                if (value === null || value === undefined) {
                  return Promise.resolve();
                }
                if (
                  !Number.isInteger(value) ||
                  value <= 0 ||
                  value > MAX_TOKEN_LIMIT
                ) {
                  return Promise.reject(
                    new Error(
                      `最大输出需为 1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')} 的正整数`
                    )
                  );
                }
                const context = getFieldValue('max_context_tokens') as
                  | number
                  | null
                  | undefined;
                if (
                  context !== null &&
                  context !== undefined &&
                  value > context
                ) {
                  return Promise.reject(
                    new Error('最大输出 tokens 不能大于最大上下文 tokens')
                  );
                }
                return Promise.resolve();
              }
            })
          ]}
        >
          <InputNumber
            style={{ width: '100%' }}
            precision={0}
            min={1}
            max={MAX_TOKEN_LIMIT}
            aria-label="最大输出 tokens"
            placeholder="如 8192，可留空"
          />
        </Form.Item>
        <Typography.Paragraph type="secondary" style={{ marginBottom: 0 }}>
          能力用于列表摘要与门户模型广场展示。
        </Typography.Paragraph>
      </Form>
    </Modal>
  );
}
