import { useMutation, useQueryClient } from '@tanstack/react-query';
import { App, Form, Input, Modal, Typography } from 'antd';
import { useEffect, useRef } from 'react';
import { adjustWallet } from '../../api/recharge';
import type { WalletRecord } from '../../api/wallets';
import { describeApiError } from '../../app/feedback';
import { formHelp } from '../../components/formHelp';
import { formatMoney, parseYuanToMicroCny } from '../../utils/money';

const { Text } = Typography;

const generateIdempotencyKey = (): string => {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  const bytes = new Uint8Array(16);
  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
    crypto.getRandomValues(bytes);
  } else {
    for (let index = 0; index < bytes.length; index += 1) {
      bytes[index] = Math.floor(Math.random() * 256);
    }
  }
  const hex = Array.from(bytes, (value) =>
    value.toString(16).padStart(2, '0')
  ).join('');
  return `adjust-${hex}`;
};

interface AdjustFormValues {
  amountText: string;
  reason: string;
  idempotencyKey?: string;
}

interface AdjustWalletModalProps {
  open: boolean;
  wallet: WalletRecord | null;
  onClose: () => void;
}

export function AdjustWalletModal({
  open,
  wallet,
  onClose
}: AdjustWalletModalProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<AdjustFormValues>();
  const idempotencyKeyRef = useRef<string | null>(null);

  useEffect(() => {
    if (!open || !wallet) {
      idempotencyKeyRef.current = null;
      return;
    }
    const key = generateIdempotencyKey();
    idempotencyKeyRef.current = key;
    form.setFieldsValue({ idempotencyKey: key });
  }, [form, open, wallet]);

  const mutation = useMutation({
    mutationFn: async (values: AdjustFormValues) => {
      const micro = parseYuanToMicroCny(values.amountText);
      if (micro === null || micro === 0 || !wallet) {
        throw new Error('调账参数无效');
      }
      const key = values.idempotencyKey?.trim() || idempotencyKeyRef.current || '';
      return adjustWallet(wallet.tenant_id, {
        amount: micro,
        reason: values.reason.trim(),
        ...(key ? { idempotency_key: key } : {})
      });
    }
  });

  const handleClose = () => {
    form.resetFields();
    onClose();
  };

  const handleSubmit = async (values: AdjustFormValues) => {
    try {
      const result = await mutation.mutateAsync(values);
      notification.success({
        message: '调账成功',
        description: `当前余额 ${formatMoney(result.wallet.balance, 'CNY')}`
      });
      await queryClient.invalidateQueries({ queryKey: ['wallets'] });
      if (wallet) {
        await queryClient.invalidateQueries({
          queryKey: ['wallet-ledger', wallet.tenant_id]
        });
      }
      handleClose();
    } catch (error) {
      const details = describeApiError(error, '调账失败');
      notification.error({
        message: '调账失败',
        description: `请求结果未知，可能已成功，请先刷新账本确认后再重试（重试会复用当前幂等键）。${details.message}${
          details.description ? ` · ${details.description}` : ''
        }`
      });
    }
  };

  const validateAmount = (_: unknown, value: string | undefined) => {
    const micro = parseYuanToMicroCny(value ?? '');
    if (micro === null) {
      return Promise.reject(
        new Error('请输入合法金额，最多两位小数，可带负号')
      );
    }
    if (micro === 0) {
      return Promise.reject(new Error('调账金额不能为 0'));
    }
    return Promise.resolve();
  };

  const validateIdempotencyKey = (_: unknown, value: string | undefined) => {
    const trimmed = value?.trim();
    if (!trimmed) {
      return Promise.reject(new Error('幂等键不能为空'));
    }
    if (trimmed.length < 8 || trimmed.length > 128) {
      return Promise.reject(new Error('幂等键长度需为 8 到 128 个字符'));
    }
    if (/\s/.test(trimmed)) {
      return Promise.reject(new Error('幂等键不能包含空白字符'));
    }
    return Promise.resolve();
  };

  return (
    <Modal
      open={open}
      title={`钱包调账${wallet ? ` · ${wallet.tenant_name}` : ''}`}
      okText="确认调账"
      cancelText="取消"
      okButtonProps={{ danger: true }}
      confirmLoading={mutation.isPending}
      onOk={() => form.submit()}
      onCancel={handleClose}
      destroyOnHidden
    >
      <Form<AdjustFormValues>
        form={form}
        layout="vertical"
        requiredMark={false}
        preserve={false}
        onFinish={handleSubmit}
      >
        {wallet && (
          <Text type="secondary">
            当前余额：{formatMoney(wallet.balance, 'CNY')}
          </Text>
        )}
        <Form.Item
          label="调账金额（元）"
          name="amountText"
          rules={[{ required: true, validator: validateAmount }]}
          tooltip={formHelp(
            '正数增加余额，负数扣减余额，最多两位小数，最小单位 0.01 元',
            360
          )}
        >
          <Input
            placeholder="例如 100.00 或 -50.00"
            aria-label="调账金额"
            autoComplete="off"
          />
        </Form.Item>
        <Form.Item
          label="调账原因"
          name="reason"
          rules={[
            { required: true, whitespace: true, message: '请填写调账原因' },
            { max: 500, message: '调账原因不能超过 500 个字符' }
          ]}
        >
          <Input.TextArea
            maxLength={500}
            rows={3}
            placeholder="请填写调账原因"
            aria-label="调账原因"
          />
        </Form.Item>
        <Form.Item
          label="幂等键（自动生成）"
          name="idempotencyKey"
          rules={[{ validator: validateIdempotencyKey }]}
          tooltip={formHelp(
            '每次打开调账弹窗自动生成，8 到 128 个字符且不含空白；本次弹窗内重试会复用同一幂等键，相同幂等键重复提交只入账一次',
            360
          )}
          extra="自动生成并锁定当前弹窗会话：失败后直接重试会复用同一幂等键，关闭弹窗后重新打开将生成新键。"
        >
          <Input
            maxLength={128}
            placeholder="自动生成的幂等键"
            aria-label="幂等键"
            autoComplete="off"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
