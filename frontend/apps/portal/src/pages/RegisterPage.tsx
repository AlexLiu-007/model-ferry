import { App, Alert, Button, Form, Input, Result, Spin, Typography } from 'antd';
import { useEffect, useState, type ReactNode } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { AppLogo } from '@model-ferry/shared-ui';
import {
  getRegistrationInfoRequest,
  registerMemberRequest,
  registerTenantRequest,
  type RegistrationInfo
} from '../api/auth';
import { showApiError } from '../app/feedback';

interface TenantFormValues {
  name: string;
  slug?: string;
  contact_email?: string;
  contact_phone?: string;
  display_name: string;
  email: string;
  password: string;
  confirm_password: string;
}

interface MemberFormValues {
  email: string;
  display_name: string;
  password: string;
  confirm_password: string;
}

const { Paragraph, Text, Title } = Typography;

const normalizeOptional = (value?: string): string | undefined => {
  const trimmed = value?.trim();
  return trimmed ? trimmed : undefined;
};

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
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = async (values: TenantFormValues) => {
    setSubmitting(true);
    try {
      await registerTenantRequest({
        name: values.name.trim(),
        slug: normalizeOptional(values.slug),
        contact_email: normalizeOptional(values.contact_email),
        contact_phone: normalizeOptional(values.contact_phone),
        email: values.email.trim(),
        display_name: values.display_name.trim(),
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
      layout="vertical"
      requiredMark={false}
      onFinish={handleSubmit}
      className="login-form"
      aria-label="租户注册表单"
    >
      <Form.Item
        label="公司名称"
        name="name"
        rules={[
          { required: true, whitespace: true, message: '请输入公司名称' },
          { max: 64, message: '公司名称不能超过 64 个字符' }
        ]}
      >
        <Input maxLength={64} autoComplete="organization" placeholder="如 Acme" />
      </Form.Item>
      <Form.Item
        label="标识（Slug）"
        name="slug"
        rules={[
          { min: 2, max: 32, message: '标识长度需为 2-32 位' },
          {
            pattern: /^[a-z0-9][a-z0-9-]*[a-z0-9]$/,
            message: '仅支持小写字母、数字与短横线，且需以字母或数字开头结尾'
          }
        ]}
      >
        <Input maxLength={32} autoComplete="off" placeholder="可选，留空自动生成" />
      </Form.Item>
      <Form.Item
        label="联系人邮箱"
        name="contact_email"
        rules={[{ pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' }]}
      >
        <Input autoComplete="off" placeholder="可选" />
      </Form.Item>
      <Form.Item
        label="联系电话"
        name="contact_phone"
        rules={[{ max: 32, message: '联系电话不能超过 32 个字符' }]}
      >
        <Input maxLength={32} autoComplete="off" placeholder="可选" />
      </Form.Item>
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
          { pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' },
          { max: 254, message: '邮箱不能超过 254 个字符' }
        ]}
      >
        <Input maxLength={254} autoComplete="email" placeholder="name@example.com" />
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
