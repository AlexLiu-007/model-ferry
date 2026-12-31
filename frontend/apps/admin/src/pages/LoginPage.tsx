import {
  ArrowRightOutlined,
  LockOutlined,
  SafetyCertificateOutlined,
  UserOutlined
} from '@ant-design/icons';
import { App, Button, Form, Input, Typography } from 'antd';
import { useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { AppLogo } from '@model-ferry/shared-ui';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';

interface LoginFormValues {
  identifier: string;
  password: string;
}

const { Paragraph, Text, Title } = Typography;

export function LoginPage() {
  const { login } = useAuth();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const [submitting, setSubmitting] = useState(false);
  const redirectTarget = ((): string => {
    const state = location.state as { from?: unknown } | null;
    const from = state?.from;
    if (
      typeof from === 'string' &&
      from.startsWith('/') &&
      !from.startsWith('//') &&
      !from.startsWith('/login')
    ) {
      return from;
    }
    return '/';
  })();

  const handleSubmit = async (values: LoginFormValues) => {
    setSubmitting(true);
    try {
      await login(values.identifier.trim(), values.password);
      navigate(redirectTarget, { replace: true });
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
            <span className="eyebrow">运营管理端</span>
            <Title level={2}>
              统一运营，清晰掌控每一次
              <wbr />
              <span className="login-brand-nowrap">模型调用</span>
            </Title>
            <Paragraph>
              管理租户、渠道与模型路由，在一个工作台内完成计费、审核与用量洞察。
            </Paragraph>
          </div>
          <div className="login-security-note">
            <SafetyCertificateOutlined aria-hidden="true" />
            <span>仅限授权运营人员访问</span>
          </div>
        </div>
        <div className="login-form-panel">
          <div className="login-form-wrap">
            <span className="eyebrow">欢迎回来</span>
            <Title level={3}>登录 Model Ferry</Title>
            <Paragraph className="login-subtitle">
              使用管理员用户名或邮箱继续
            </Paragraph>
            <Form<LoginFormValues>
              layout="vertical"
              requiredMark={false}
              onFinish={handleSubmit}
              autoComplete="on"
              className="login-form"
            >
              <Form.Item
                label="账号"
                name="identifier"
                rules={[{ required: true, message: '请输入用户名或邮箱' }]}
              >
                <Input
                  size="large"
                  prefix={<UserOutlined aria-hidden="true" />}
                  placeholder="用户名或邮箱"
                  autoComplete="username"
                  aria-label="账号"
                />
              </Form.Item>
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
              Model Ferry 模渡 · 运营管理平台
            </Text>
          </div>
        </div>
      </section>
    </main>
  );
}
