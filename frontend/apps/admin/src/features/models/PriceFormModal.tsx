import { Form, Input, InputNumber, Modal, Row, Col, Select, Typography } from 'antd';
import type { ModelAliasSummary } from '../../api/models';
import type { ModelPriceSummary } from '../../api/prices';
import { MAX_PRICE_VALUE, PRICE_UNIT_HELPER } from './constants';

export interface PriceFormValues {
  alias_id: string;
  currency: string;
  sale_input_per_million: number;
  sale_output_per_million: number;
  sale_cached_input_per_million: number;
  sale_cache_write_per_million: number;
  sale_reasoning_per_million: number;
  cost_input_per_million: number;
  cost_output_per_million: number;
  cost_cached_input_per_million: number;
  cost_cache_write_per_million: number;
  cost_reasoning_per_million: number;
  per_request: number;
}

interface PriceFormModalProps {
  open: boolean;
  record: ModelPriceSummary | null;
  models: ModelAliasSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: PriceFormValues) => Promise<void>;
}

const priceRules = [
  { required: true, message: '请输入金额（未使用填 0）' },
  {
    type: 'number' as const,
    min: 0,
    max: MAX_PRICE_VALUE,
    message: '金额需为 0 到 1000000000000 之间的整数（微单位）'
  }
];

interface PriceFieldProps {
  label: string;
  name: keyof PriceFormValues;
  ariaLabel: string;
}

function PriceField({ label, name, ariaLabel }: PriceFieldProps) {
  return (
    <Col span={12}>
      <Form.Item label={label} name={name} rules={priceRules}>
        <InputNumber
          precision={0}
          style={{ width: '100%' }}
          aria-label={ariaLabel}
          placeholder="0"
        />
      </Form.Item>
    </Col>
  );
}

export function PriceFormModal({
  open,
  record,
  models,
  submitting,
  onCancel,
  onSubmit
}: PriceFormModalProps) {
  const [form] = Form.useForm<PriceFormValues>();
  const isEdit = record !== null;
  const aliasOptions = models.map((model) => ({
    label: model.owned_by
      ? `${model.name}（${model.owned_by}）`
      : model.name,
    value: model.id
  }));

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑模型价格' : '新建模型价格'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      width={720}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-model-price'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          alias_id: record?.alias_id ?? undefined,
          currency: record?.currency ?? 'USD',
          sale_input_per_million: record?.sale_input_per_million ?? 0,
          sale_output_per_million: record?.sale_output_per_million ?? 0,
          sale_cached_input_per_million:
            record?.sale_cached_input_per_million ?? 0,
          sale_cache_write_per_million:
            record?.sale_cache_write_per_million ?? 0,
          sale_reasoning_per_million: record?.sale_reasoning_per_million ?? 0,
          cost_input_per_million: record?.cost_input_per_million ?? 0,
          cost_output_per_million: record?.cost_output_per_million ?? 0,
          cost_cached_input_per_million:
            record?.cost_cached_input_per_million ?? 0,
          cost_cache_write_per_million:
            record?.cost_cache_write_per_million ?? 0,
          cost_reasoning_per_million: record?.cost_reasoning_per_million ?? 0,
          per_request: record?.per_request ?? 0
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Typography.Paragraph type="secondary" style={{ marginBottom: 12 }}>
          {PRICE_UNIT_HELPER}
        </Typography.Paragraph>
        <Row gutter={12}>
          <Col span={12}>
            <Form.Item
              label="模型别名"
              name="alias_id"
              rules={[{ required: true, message: '请选择模型别名' }]}
            >
              <Select
                showSearch
                optionFilterProp="label"
                disabled={isEdit}
                options={aliasOptions}
                aria-label="价格模型别名"
                placeholder="选择模型别名"
              />
            </Form.Item>
          </Col>
          <Col span={12}>
            <Form.Item
              label="币种"
              name="currency"
              rules={[
                { required: true, message: '请输入币种' },
                {
                  pattern: /^[A-Z]{3}$/,
                  message: '币种需为 3 位大写字母（如 USD）'
                }
              ]}
            >
              <Input maxLength={3} autoComplete="off" aria-label="币种" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={12}>
          <PriceField
            label="售价 · 输入（/百万 token）"
            name="sale_input_per_million"
            ariaLabel="售价输入"
          />
          <PriceField
            label="售价 · 输出（/百万 token）"
            name="sale_output_per_million"
            ariaLabel="售价输出"
          />
          <PriceField
            label="售价 · 缓存读取（/百万 token）"
            name="sale_cached_input_per_million"
            ariaLabel="售价缓存读取"
          />
          <PriceField
            label="售价 · 缓存写入（/百万 token）"
            name="sale_cache_write_per_million"
            ariaLabel="售价缓存写入"
          />
          <PriceField
            label="售价 · 推理（/百万 token）"
            name="sale_reasoning_per_million"
            ariaLabel="售价推理"
          />
          <PriceField
            label="成本 · 输入（/百万 token）"
            name="cost_input_per_million"
            ariaLabel="成本输入"
          />
          <PriceField
            label="成本 · 输出（/百万 token）"
            name="cost_output_per_million"
            ariaLabel="成本输出"
          />
          <PriceField
            label="成本 · 缓存读取（/百万 token）"
            name="cost_cached_input_per_million"
            ariaLabel="成本缓存读取"
          />
          <PriceField
            label="成本 · 缓存写入（/百万 token）"
            name="cost_cache_write_per_million"
            ariaLabel="成本缓存写入"
          />
          <PriceField
            label="成本 · 推理（/百万 token）"
            name="cost_reasoning_per_million"
            ariaLabel="成本推理"
          />
          <PriceField
            label="每请求固定费（微单位/次）"
            name="per_request"
            ariaLabel="每请求固定费"
          />
        </Row>
      </Form>
    </Modal>
  );
}
