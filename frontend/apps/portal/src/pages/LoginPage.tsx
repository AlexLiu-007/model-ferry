import {
  ArrowRightOutlined,
  LockOutlined,
  MailOutlined,
  SafetyCertificateOutlined
} from '@ant-design/icons';
import { App, Button, Form, Input, Typography } from 'antd';
import { useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router-dom';
import { AppLogo } from '@model-ferry/shared-ui';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';

interface LoginFormValues {
  email: string;
  password: string;
}

const { Paragraph, Text, Title } = Typography;

export function LoginPage() {
  const { login } = useAuth();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = async (values: LoginFormValues) => {
    setSubmitting(true);
    try {
      await login(values.email.trim(), values.password);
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
              使用租户账号邮箱与密码继续
            </Paragraph>
            <Form<LoginFormValues>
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
              还没有租户账号？
              <Link to="/register">立即注册</Link>
            </Text>
          </div>
        </div>
      </section>
    </main>
  );
}
