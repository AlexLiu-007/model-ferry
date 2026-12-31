import {
  ArrowRightOutlined,
  LockOutlined,
  MailOutlined,
  SafetyCertificateOutlined
} from '@ant-design/icons';
import { App, Button, Form, Input, Segmented, Typography } from 'antd';
import { useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { AppLogo } from '@model-ferry/shared-ui';
import { getPublicConfigRequest, sendEmailCodeRequest } from '../api/auth';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';
import { EmailCodeField } from '../components/EmailCodeField';

interface LoginFormValues {
  email: string;
  password?: string;
  email_code?: string;
}

type LoginMode = 'password' | 'code';

const { Paragraph, Text, Title } = Typography;

export function LoginPage() {
  const { login, loginWithCode } = useAuth();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const [form] = Form.useForm<LoginFormValues>();
  const [mode, setMode] = useState<LoginMode>('password');
  const [submitting, setSubmitting] = useState(false);
  const publicConfigQuery = useQuery({
    queryKey: ['portal-public-config'],
    queryFn: () => getPublicConfigRequest()
  });
  const registrationEnabled =
    publicConfigQuery.data?.registration_enabled !== false;

  const handleModeChange = (next: LoginMode) => {
    const email = form.getFieldValue('email');
    setMode(next);
    form.resetFields();
    if (email) {
      form.setFieldsValue({ email });
    }
  };

  const handleSubmit = async (values: LoginFormValues) => {
    setSubmitting(true);
    try {
      const email = values.email.trim();
      if (mode === 'password') {
        await login(email, values.password ?? '');
      } else {
        await loginWithCode(email, (values.email_code ?? '').trim());
      }
      const state = location.state;
      const from =
        state &&
        typeof state === 'object' &&
        'from' in state &&
        typeof state.from === 'string'
          ? state.from
          : null;
      navigate(from && from !== '/' && from !== '/login' ? from : '/usage', {
        replace: true
      });
    } catch (error) {
      showApiError(notification, error, '登录失败，请稍后重试');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <main className="login-page">
      <section className="login-panel">
        <div className="login-brand-panel">
          <AppLogo
            src="/brand/logo-lockup-light.svg"
            markSrc="/brand/logo-icon.svg"
          />
          <div className="login-brand-copy">
            <span className="eyebrow">租户门户</span>
            <Title level={2}>管理租户成员，连接每一次模型调用</Title>
            <Paragraph>
              登录 Model Ferry 模渡租户门户，查看租户信息并邀请成员加入。
            </Paragraph>
          </div>
          <div className="login-security-note">
            <SafetyCertificateOutlined aria-hidden="true" />
            <span>仅限租户成员访问</span>
          </div>
        </div>
        <div className="login-form-panel">
          <div className="login-form-wrap">
            <span className="eyebrow">欢迎回来</span>
            <Title level={3}>登录 Model Ferry</Title>
            <Paragraph className="login-subtitle">
              {mode === 'password'
                ? '使用租户账号邮箱与密码继续'
                : '使用租户账号邮箱与验证码继续'}
            </Paragraph>
            <Segmented<LoginMode>
              block
              value={mode}
              onChange={handleModeChange}
              options={[
                { label: '密码登录', value: 'password' },
                { label: '验证码登录', value: 'code' }
              ]}
              className="login-mode-switch"
            />
            <Form<LoginFormValues>
              form={form}
              layout="vertical"
              requiredMark={false}
              onFinish={handleSubmit}
              autoComplete="on"
              className="login-form"
            >
              <Form.Item
                label="邮箱"
                name="email"
                rules={[
                  { required: true, message: '请输入邮箱' },
                  { pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' }
                ]}
              >
                <Input
                  size="large"
                  prefix={<MailOutlined aria-hidden="true" />}
                  placeholder="name@example.com"
                  autoComplete="email"
                  aria-label="邮箱"
                />
              </Form.Item>
              {mode === 'password' ? (
                <Form.Item
                  label="密码"
                  name="password"
                  rules={[{ required: true, message: '请输入密码' }]}
                >
                  <Input.Password
                    size="large"
                    prefix={<LockOutlined aria-hidden="true" />}
                    placeholder="请输入登录密码"
                    autoComplete="current-password"
                    aria-label="密码"
                  />
                </Form.Item>
              ) : (
                <EmailCodeField
                  disabled={submitting}
                  getEmail={() => form.getFieldValue('email')}
                  onSend={(email) =>
                    sendEmailCodeRequest({ purpose: 'portal_login', email })
                  }
                />
              )}
              <Button
                type="primary"
                htmlType="submit"
                size="large"
                block
                loading={submitting}
                className="login-submit"
              >
                登录
                <ArrowRightOutlined aria-hidden="true" />
              </Button>
            </Form>
            <Text type="secondary" className="login-footnote">
              还没有租户账号？
              {registrationEnabled ? (
                <Link to="/register">立即注册</Link>
              ) : (
                <span>暂未开放自助注册</span>
              )}
            </Text>
          </div>
        </div>
      </section>
    </main>
  );
}
