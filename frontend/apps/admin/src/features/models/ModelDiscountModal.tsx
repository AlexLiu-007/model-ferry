import { useMutation, useQueryClient } from '@tanstack/react-query';
import {
  App,
  Form,
  InputNumber,
  Modal
} from 'antd';
import { useEffect } from 'react';
import { updateModelAlias, type ModelAliasSummary } from '../../api/models';
import { showApiError } from '../../app/feedback';
import { formHelp } from '../../components/formHelp';
import {
  MULTIPLIER_MAX,
  MULTIPLIER_MIN
} from './constants';

interface DiscountFormValues {
  discount: number;
}

export interface ModelDiscountModalProps {
  alias: ModelAliasSummary | null;
  onClose: () => void;
}

export function ModelDiscountModal({
  alias,
  onClose
}: ModelDiscountModalProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<DiscountFormValues>();

  const saveMutation = useMutation({
    mutationFn: ({
      id,
      discount
    }: {
      id: string;
      discount: number;
    }) =>
      updateModelAlias(id, {
        discount_bp: Math.round(discount * 10000)
      })
  });

  useEffect(() => {
    if (alias) {
      form.resetFields();
      form.setFieldsValue({
        discount: (alias.discount_bp ?? 10000) / 10000
      });
    }
  }, [alias, form]);

  return (
    <Modal
      open={alias !== null}
      title={alias ? `设置模型折扣 · ${alias.name}` : '设置模型折扣'}
      okText="保存"
      cancelText="取消"
      confirmLoading={saveMutation.isPending}
      onCancel={onClose}
      onOk={() => form.submit()}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        requiredMark={false}
        onFinish={async (values) => {
          if (!alias) {
            return;
          }
          try {
            await saveMutation.mutateAsync({
              id: alias.id,
              discount: values.discount
            });
            notification.success({ message: '模型折扣已更新' });
            onClose();
            await queryClient.invalidateQueries({
              queryKey: ['model-aliases']
            });
          } catch (error) {
            showApiError(notification, error, '更新模型折扣失败');
          }
        }}
      >
        <Form.Item
          label="默认折扣"
          name="discount"
          tooltip={formHelp(
            '1.0 表示无折扣；0.8 表示 8 折。仅在未命中租户折扣时生效。',
            340
          )}
          rules={[
            { required: true, message: '请输入折扣' },
            {
              type: 'number',
              min: MULTIPLIER_MIN,
              max: MULTIPLIER_MAX,
              message: '折扣需在 0.0001 到 10.0 之间'
            },
            {
              validator: (_, value: number | undefined) => {
                if (value === undefined || value === null) {
                  return Promise.resolve();
                }
                if (
                  Math.abs(value * 10000 - Math.round(value * 10000)) >=
                  1e-6
                ) {
                  return Promise.reject(new Error('折扣最多 4 位小数'));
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
            aria-label="模型默认折扣"
            placeholder="1.0"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
