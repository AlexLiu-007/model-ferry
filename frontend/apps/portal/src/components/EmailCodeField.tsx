import { App, Button, Form, Input, Space } from 'antd';
import { useEffect, useState, type ChangeEventHandler } from 'react';
import type { SendEmailCodeResult } from '../api/auth';
import { showApiError } from '../app/feedback';

const EMAIL_PATTERN = /^\S+@\S+$/;

function EmailCodeControl({
  value,
  onChange,
  id,
  getEmail,
  onSend,
  disabled
}: {
  value?: string;
  onChange?: ChangeEventHandler<HTMLInputElement>;
  id?: string;
  getEmail: () => string | undefined;
  onSend: (email: string) => Promise<SendEmailCodeResult>;
  disabled?: boolean;
}) {
  const { notification } = App.useApp();
  const [sending, setSending] = useState(false);
  const [seconds, setSeconds] = useState(0);

  useEffect(() => {
    if (seconds <= 0) {
      return;
    }
    const timer = window.setTimeout(() => setSeconds((value) => value - 1), 1000);
    return () => window.clearTimeout(timer);
  }, [seconds]);

  const handleSend = async () => {
    const email = getEmail()?.trim() ?? '';
    if (!EMAIL_PATTERN.test(email)) {
      notification.warning({ message: '请先输入有效邮箱再获取验证码' });
      return;
    }
    setSending(true);
    try {
      const result = await onSend(email);
      if (result.dev_code) {
        notification.info({
          message: '开发环境验证码已写入数据库',
          description: `验证码：${result.dev_code}（10 分钟内有效）`,
          duration: 15
        });
      } else {
        notification.success({
          message: '验证码已发送，请查收邮箱（10 分钟内有效）'
        });
      }
      setSeconds(60);
    } catch (error) {
      showApiError(notification, error, '验证码发送失败，请稍后重试');
    } finally {
      setSending(false);
    }
  };

  return (
    <Space.Compact block>
      <Input
        id={id}
        value={value}
        onChange={onChange}
        maxLength={6}
        inputMode="numeric"
        autoComplete="one-time-code"
        placeholder="6 位验证码"
      />
      <Button
        loading={sending}
        disabled={disabled || seconds > 0}
        onClick={() => void handleSend()}
      >
        {seconds > 0 ? `${seconds}s 后重发` : '发送验证码'}
      </Button>
    </Space.Compact>
  );
}

export function EmailCodeField({
  getEmail,
  onSend,
  disabled
}: {
  getEmail: () => string | undefined;
  onSend: (email: string) => Promise<SendEmailCodeResult>;
  disabled?: boolean;
}) {
  return (
    <Form.Item
      label="邮箱验证码"
      name="email_code"
      rules={[
        { required: true, message: '请输入邮箱验证码' },
        { pattern: /^\d{6}$/, message: '验证码为 6 位数字' }
      ]}
    >
      <EmailCodeControl
        getEmail={getEmail}
        onSend={onSend}
        disabled={disabled}
      />
    </Form.Item>
  );
}
