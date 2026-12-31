import { Form, InputNumber, Modal } from 'antd';
import { useEffect } from 'react';
import type { ChannelSummary } from '../../api/channels';
import { formHelp } from '../../components/formHelp';
import { MULTIPLIER_MAX, MULTIPLIER_MIN } from '../models/constants';

export interface ChannelCostDiscountFormValues {
  cost_discount: number;
}

interface ChannelCostDiscountModalProps {
  channel: ChannelSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: ChannelCostDiscountFormValues) => Promise<void>;
}

export function ChannelCostDiscountModal({
  channel,
  submitting,
  onCancel,
  onSubmit
}: ChannelCostDiscountModalProps) {
  const [form] = Form.useForm<ChannelCostDiscountFormValues>();

  useEffect(() => {
    if (!channel) {
      return;
    }
    form.setFieldsValue({
      cost_discount: (channel.cost_discount_bp ?? 10000) / 10000
    });
  }, [channel, form]);

  return (
    <Modal
      open={channel !== null}
      title={channel ? `设置成本折扣 · ${channel.name}` : '设置成本折扣'}
      okText="保存"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={channel?.id ?? 'channel-cost'}
        form={form}
        layout="vertical"
        requiredMark={false}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="成本折扣"
          name="cost_discount"
          tooltip={formHelp(
            '渠道采购成本折扣，例如 5 折填 0.5；仅影响上游成本与毛利，不影响租户售价',
            320
          )}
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
      </Form>
    </Modal>
  );
}
