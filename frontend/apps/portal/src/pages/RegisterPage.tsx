import {
  Alert,
  App,
  Button,
  Form,
  Input,
  Result,
  Space,
  Spin,
  Typography
} from 'antd';
import {
  useEffect,
  useState,
  type ChangeEventHandler,
  type ReactNode
} from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { AppLogo } from '@model-ferry/shared-ui';
import {
  getRegistrationInfoRequest,
  registerMemberRequest,
  registerTenantRequest,
  sendEmailCodeRequest,
  type RegistrationInfo,
  type SendEmailCodeResult
} from '../api/auth';
import { showApiError } from '../app/feedback';

interface TenantFormValues {
  display_name: string;
  email: string;
  email_code: string;
  password: string;
  confirm_password: string;
}

interface MemberFormValues {
  email: string;
  display_name: string;
  email_code: string;
  password: string;
  confirm_password: string;
}

const { Paragraph, Text, Title } = Typography;

const EMAIL_PATTERN = /^\S+@\S+$/;

const confirmPasswordRules = (field: string) => [
  { required: true, message: '请再次输入密码' },
  ({ getFieldValue }: { getFieldValue: (name: string) => string }) => ({
    validator(_: unknown, value: string) {
      if (!value || getFieldValue(field) === value) {
        return Promise.resolve();
      }
      return Promise.reject(new Error('两次输入的密码不一致'));
    }
  })
];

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

function EmailCodeField({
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

function RegisterShell({
  title,
  subtitle,
  children
}: {
  title: string;
  subtitle: string;
  children: ReactNode;
}) {
  return (
    <main className="login-page">
      <section className="register-panel">
        <div className="register-brand">
          <AppLogo
            src="/brand/logo-lockup-light.svg"
            markSrc="/brand/logo-icon.svg"
          />
          <span className="eyebrow">租户门户</span>
        </div>
        <Title level={3}>{title}</Title>
        <Paragraph className="login-subtitle">{subtitle}</Paragraph>
        {children}
        <Text type="secondary" className="login-footnote">
          已有账号？<Link to="/login">返回登录</Link>
        </Text>
      </section>
    </main>
  );
}

function TenantRegisterForm() {
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const [form] = Form.useForm<TenantFormValues>();
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = async (values: TenantFormValues) => {
    setSubmitting(true);
    try {
      await registerTenantRequest({
        email: values.email.trim(),
        display_name: values.display_name.trim(),
        email_code: values.email_code.trim(),
        password: values.password
      });
      notification.success({ message: '租户注册成功，请登录' });
      navigate('/login', { replace: true });
    } catch (error) {
      showApiError(notification, error, '注册失败，请稍后重试');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Form<TenantFormValues>
      form={form}
      layout="vertical"
      requiredMark={false}
      onFinish={handleSubmit}
      className="login-form"
      aria-label="租户注册表单"
    >
      <Form.Item
        label="显示名称"
        name="display_name"
        rules={[
          { required: true, whitespace: true, message: '请输入显示名称' },
          { max: 64, message: '显示名称不能超过 64 个字符' }
        ]}
      >
        <Input maxLength={64} autoComplete="name" placeholder="管理员姓名" />
      </Form.Item>
      <Form.Item
        label="邮箱"
        name="email"
        rules={[
          { required: true, message: '请输入邮箱' },
          { pattern: EMAIL_PATTERN, message: '请输入有效的邮箱地址' },
          { max: 254, message: '邮箱不能超过 254 个字符' }
        ]}
      >
        <Input maxLength={254} autoComplete="email" placeholder="name@example.com" />
      </Form.Item>
      <EmailCodeField
        disabled={submitting}
        getEmail={() => form.getFieldValue('email')}
        onSend={(email) =>
          sendEmailCodeRequest({ purpose: 'tenant_register', email })
        }
      />
      <Form.Item
        label="密码"
        name="password"
        rules={[
          { required: true, message: '请输入密码' },
          { min: 8, message: '密码至少 8 位' }
        ]}
      >
        <Input.Password autoComplete="new-password" placeholder="至少 8 位" />
      </Form.Item>
      <Form.Item
        label="确认密码"
        name="confirm_password"
        dependencies={['password']}
        rules={confirmPasswordRules('password')}
      >
        <Input.Password autoComplete="new-password" placeholder="再次输入密码" />
      </Form.Item>
      <Button
        type="primary"
        htmlType="submit"
        size="large"
        block
        loading={submitting}
        className="login-submit"
      >
        注册租户
      </Button>
    </Form>
  );
}

function MemberRegisterForm({
  token,
  info
}: {
  token: string;
  info: RegistrationInfo;
}) {
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = async (values: MemberFormValues) => {
    setSubmitting(true);
    try {
      await registerMemberRequest({
        token,
        email: info.email,
        display_name: values.display_name.trim(),
        email_code: values.email_code.trim(),
        password: values.password
      });
      notification.success({ message: '成员注册成功，请登录' });
      navigate('/login', { replace: true });
    } catch (error) {
      showApiError(notification, error, '注册失败，请稍后重试');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <Alert
        className="register-invite-info"
        type="info"
        showIcon
        message={`你正在加入租户「${info.tenant_name}」`}
      />
      <Form<MemberFormValues>
        layout="vertical"
        requiredMark={false}
        initialValues={{ email: info.email }}
        onFinish={handleSubmit}
        className="login-form"
        aria-label="成员注册表单"
      >
        <Form.Item label="邮箱" name="email">
          <Input readOnly disabled aria-label="注册邮箱" />
        </Form.Item>
        <EmailCodeField
          disabled={submitting}
          getEmail={() => info.email}
          onSend={() =>
            sendEmailCodeRequest({ purpose: 'member_register', token })
          }
        />
        <Form.Item
          label="显示名称"
          name="display_name"
          rules={[
            { required: true, whitespace: true, message: '请输入显示名称' },
            { max: 64, message: '显示名称不能超过 64 个字符' }
          ]}
        >
          <Input maxLength={64} autoComplete="name" placeholder="成员姓名" />
        </Form.Item>
        <Form.Item
          label="密码"
          name="password"
          rules={[
            { required: true, message: '请输入密码' },
            { min: 8, message: '密码至少 8 位' }
          ]}
        >
          <Input.Password autoComplete="new-password" placeholder="至少 8 位" />
        </Form.Item>
        <Form.Item
          label="确认密码"
          name="confirm_password"
          dependencies={['password']}
          rules={confirmPasswordRules('password')}
        >
          <Input.Password autoComplete="new-password" placeholder="再次输入密码" />
        </Form.Item>
        <Button
          type="primary"
          htmlType="submit"
          size="large"
          block
          loading={submitting}
          className="login-submit"
        >
          注册并加入
        </Button>
      </Form>
    </>
  );
}

function InviteRegister({ token }: { token: string }) {
  const [info, setInfo] = useState<RegistrationInfo | null>(null);
  const [state, setState] = useState<'loading' | 'valid' | 'invalid'>('loading');

  useEffect(() => {
    let active = true;
    setState('loading');
    setInfo(null);
    void getRegistrationInfoRequest(token)
      .then((result) => {
        if (active) {
          setInfo(result);
          setState('valid');
        }
      })
      .catch(() => {
        if (active) {
          setState('invalid');
        }
      });
    return () => {
      active = false;
    };
  }, [token]);

  if (state === 'loading') {
    return (
      <div className="register-loading" role="status" aria-label="正在校验邀请链接">
        <Spin />
        <span>正在校验邀请链接...</span>
      </div>
    );
  }

  if (state === 'invalid' || !info) {
    return (
      <Result
        status="warning"
        title="邀请链接不可用"
        subTitle="邀请链接无效或已过期，请联系租户管理员重新生成"
        extra={<Link to="/login">返回登录</Link>}
      />
    );
  }

  return <MemberRegisterForm token={token} info={info} />;
}

export function RegisterPage() {
  const [searchParams] = useSearchParams();
  const token = searchParams.get('token')?.trim() ?? '';

  if (token) {
    return (
      <RegisterShell title="加入租户" subtitle="完成验证后设置你的成员账号">
        <InviteRegister token={token} />
      </RegisterShell>
    );
  }

  return (
    <RegisterShell
      title="注册租户"
      subtitle="创建租户并成为管理员，开始使用 Model Ferry 模渡"
    >
      <TenantRegisterForm />
    </RegisterShell>
  );
}
