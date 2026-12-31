import { useQuery } from '@tanstack/react-query';
import {
  Col,
  Divider,
  Form,
  Input,
  InputNumber,
  Modal,
  Row,
  Select,
  Switch,
  Tooltip,
  Typography
} from 'antd';
import { useEffect } from 'react';
import { fetchAllProviders } from '../../api/options';
import { formHelp } from '../../components/formHelp';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import type {
  EntryProtocol,
  ModelAliasStatus,
  ModelAliasSummary,
  ModelModality,
  ReasoningEffort
} from '../../api/models';
import {
  DEFAULT_CAPABILITIES,
  ENTRY_PROTOCOL_OPTIONS,
  MAX_TOKEN_LIMIT,
  MODALITY_OPTIONS,
  MODEL_ALIAS_NAME_PATTERN,
  REASONING_EFFORT_OPTIONS,
  STATUS_OPTIONS,
  normalizeEntryProtocols,
  normalizeReasoningEfforts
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
  thinking_enabled: boolean;
  reasoning_efforts: ReasoningEffort[];
  entry_protocols: EntryProtocol[];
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
    queryFn: fetchAllProviders,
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
      max_context_tokens:
        record?.max_context_tokens ?? DEFAULT_CAPABILITIES.max_context_tokens,
      max_output_tokens:
        record?.max_output_tokens ?? DEFAULT_CAPABILITIES.max_output_tokens,
      thinking_enabled:
        record?.thinking_enabled ?? DEFAULT_CAPABILITIES.thinking_enabled,
      reasoning_efforts: normalizeReasoningEfforts(
        record?.reasoning_efforts ?? DEFAULT_CAPABILITIES.reasoning_efforts
      ),
      entry_protocols: normalizeEntryProtocols(
        record?.entry_protocols ?? DEFAULT_CAPABILITIES.entry_protocols
      )
    });
  }, [form, open, record]);

  return (
    <Modal
      open={open}
      width={760}
      title={isEdit ? '编辑模型别名' : '新建模型别名'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <OptionsTruncatedHint truncated={providersQuery.data?.truncated} />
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
          max_context_tokens:
            record?.max_context_tokens ??
            DEFAULT_CAPABILITIES.max_context_tokens,
          max_output_tokens:
            record?.max_output_tokens ?? DEFAULT_CAPABILITIES.max_output_tokens,
          thinking_enabled:
            record?.thinking_enabled ?? DEFAULT_CAPABILITIES.thinking_enabled,
          reasoning_efforts: normalizeReasoningEfforts(
            record?.reasoning_efforts ?? DEFAULT_CAPABILITIES.reasoning_efforts
          ),
          entry_protocols: normalizeEntryProtocols(
            record?.entry_protocols ?? DEFAULT_CAPABILITIES.entry_protocols
          )
        }}
        onFinish={(values) => {
          void onSubmit({
            ...values,
            name: values.name.trim().toLowerCase(),
            input_modalities: values.input_modalities ?? ['text'],
            output_modalities: values.output_modalities ?? ['text'],
            supports_structured_output: Boolean(
              values.supports_structured_output
            ),
            supports_tools: Boolean(values.supports_tools),
            max_context_tokens: values.max_context_tokens ?? null,
            max_output_tokens: values.max_output_tokens ?? null,
            thinking_enabled: values.thinking_enabled ?? true,
            reasoning_efforts: normalizeReasoningEfforts(
              values.reasoning_efforts ?? DEFAULT_CAPABILITIES.reasoning_efforts
            ),
            entry_protocols: normalizeEntryProtocols(
              values.entry_protocols ?? DEFAULT_CAPABILITIES.entry_protocols
            )
          });
        }}
      >
        <Form.Item
          label={
            isEdit ? (
              <Tooltip title="创建后不可修改">
                <span>模型别名</span>
              </Tooltip>
            ) : (
              '模型别名'
            )
          }
          name="name"
          extra={
            isEdit ? (
              '创建后不可修改'
            ) : (
              <Typography.Text type="danger">
                模型别名创建后不可修改，请仔细填写（自动转为小写）
              </Typography.Text>
            )
          }
          rules={
            isEdit
              ? []
              : [
                  { required: true, whitespace: true, message: '请输入模型别名' },
                  { max: 64, message: '模型别名不能超过 64 个字符' },
                  {
                    pattern: MODEL_ALIAS_NAME_PATTERN,
                    message:
                      '模型别名仅支持字母、数字与 . _ / - 字符（最多 64 个字符，以字母或数字开头）'
                  }
                ]
          }
        >
          <Input
            maxLength={64}
            autoComplete="off"
            disabled={isEdit}
            title={isEdit ? '创建后不可修改' : undefined}
            aria-label="模型别名"
            placeholder="如 gpt-4o（自动转为小写）"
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
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="模型别名状态" />
        </Form.Item>
        <Form.Item
          label="对外协议"
          name="entry_protocols"
          tooltip={formHelp(
            '可多选，至少选择一种；默认四协议全开。未启用的入口协议请求将返回 403 protocol_not_enabled',
            400
          )}
          rules={[
            {
              validator: (_, value: EntryProtocol[] | undefined) =>
                (value ?? []).length > 0
                  ? Promise.resolve()
                  : Promise.reject(new Error('请至少选择一种对外协议'))
            }
          ]}
        >
          <Select
            mode="multiple"
            allowClear
            options={ENTRY_PROTOCOL_OPTIONS}
            aria-label="对外协议"
            placeholder="选择对外协议"
          />
        </Form.Item>
        <Divider orientation="left" plain>
          模型能力
        </Divider>
        <Row gutter={16}>
          <Col span={12}>
            <Form.Item
              label="输入模态"
              name="input_modalities"
              tooltip={formHelp('可多选，至少选择一种；默认文本', 260)}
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
          </Col>
          <Col span={12}>
            <Form.Item
              label="输出模态"
              name="output_modalities"
              tooltip={formHelp('可多选，至少选择一种；默认文本', 260)}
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
          </Col>
        </Row>
        <Row gutter={16}>
          <Col span={12}>
            <Form.Item
              label="支持结构化输出"
              name="supports_structured_output"
              valuePropName="checked"
            >
              <Switch aria-label="支持结构化输出" />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item
              label="支持工具"
              name="supports_tools"
              valuePropName="checked"
            >
              <Switch aria-label="支持工具" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col span={12}>
            <Form.Item
              label="最大上下文 tokens"
              name="max_context_tokens"
              tooltip={formHelp(
                `可选正整数，1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')}`,
                260
              )}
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
          </Col>
          <Col span={12}>
            <Form.Item
              label="最大输出 tokens"
              name="max_output_tokens"
              dependencies={['max_context_tokens']}
              tooltip={formHelp(
                `可选正整数，1 ~ ${MAX_TOKEN_LIMIT.toLocaleString('en-US')}，且不超过最大上下文`,
                300
              )}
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
          </Col>
        </Row>
        <Divider orientation="left" plain>
          思考模式
        </Divider>
        <Form.Item
          noStyle
          shouldUpdate={(prev, current) =>
            prev.thinking_enabled !== current.thinking_enabled
          }
        >
          {({ getFieldValue }) => {
            const thinkingEnabled =
              (getFieldValue('thinking_enabled') as boolean | undefined) ??
              true;
            return (
              <Row gutter={16}>
                <Col span={12}>
                  <Form.Item
                    label="思考模式"
                    name="thinking_enabled"
                    valuePropName="checked"
                    tooltip={formHelp(
                      thinkingEnabled
                        ? '开启后按推理强度控制思考深度'
                        : '关闭后不启用推理',
                      260
                    )}
                  >
                    <Switch aria-label="思考模式" />
                  </Form.Item>
                </Col>
                <Col span={12}>
                  <Form.Item
                    label="推理强度"
                    name="reasoning_efforts"
                    tooltip={formHelp(
                      [
                        '请求 effort 映射：minimal→low、low→low、medium→high、high→high、xhigh→high、max→max、ultra→max',
                        '未传 effort 默认 high（若未支持则取所选最高档）；目标档未选中时取 ≤ 目标档的最高所选档，否则取所选最低档'
                      ].join('\n'),
                      480
                    )}
                    rules={[
                      {
                        validator: (_, value: ReasoningEffort[] | undefined) =>
                          (value ?? []).length > 0
                            ? Promise.resolve()
                            : Promise.reject(
                                new Error('请至少选择一种推理强度')
                              )
                      }
                    ]}
                  >
                    <Select
                      mode="multiple"
                      allowClear
                      aria-label="推理强度"
                      disabled={!thinkingEnabled}
                      options={REASONING_EFFORT_OPTIONS}
                      placeholder="选择推理强度"
                    />
                  </Form.Item>
                </Col>
              </Row>
            );
          }}
        </Form.Item>
        <Form.Item
          label="描述"
          name="description"
          rules={[{ max: 500, message: '描述不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} aria-label="模型描述" />
        </Form.Item>
        <Typography.Paragraph type="secondary" style={{ marginBottom: 0 }}>
          能力用于列表摘要与门户模型广场展示。
        </Typography.Paragraph>
      </Form>
    </Modal>
  );
}
