import {
  ApiOutlined,
  KeyOutlined,
  RocketOutlined,
  WalletOutlined
} from '@ant-design/icons';
import { Button, Card, Col, Row } from 'antd';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';

const ONBOARDING_DISMISSED_KEY_PREFIX = 'mf_portal_onboarding_dismissed';

export const onboardingDismissedKey = (
  tenantId: string,
  userId: string
): string => `${ONBOARDING_DISMISSED_KEY_PREFIX}:${tenantId}:${userId}`;

export function OnboardingCard({
  isOwner,
  tenantId,
  userId
}: {
  isOwner: boolean;
  tenantId: string;
  userId: string;
}) {
  const navigate = useNavigate();
  const storageKey = onboardingDismissedKey(tenantId, userId);
  const [dismissed, setDismissed] = useState(
    () => window.localStorage.getItem(storageKey) === '1'
  );

  if (dismissed) {
    return null;
  }

  const dismiss = () => {
    window.localStorage.setItem(storageKey, '1');
    setDismissed(true);
  };

  return (
    <Card
      className="portal-card onboarding-card"
      title={
        <span className="onboarding-card__title">
          快速开始
          <span className="onboarding-card__subtitle">
            还没有调用记录，三步完成首次模型调用
          </span>
        </span>
      }
      extra={
        <Button type="text" size="small" onClick={dismiss}>
          不再提示
        </Button>
      }
    >
      <Row gutter={[16, 16]}>
        <Col xs={24} md={8}>
          <div className="onboarding-step">
            <span className="onboarding-step__index">1</span>
            <KeyOutlined
              className="onboarding-step__icon"
              aria-hidden="true"
            />
            <strong>创建 API Key</strong>
            <p>为应用创建访问凭证，并选择允许访问的模型范围。</p>
            <Button
              type="primary"
              ghost
              size="small"
              onClick={() => navigate('/keys')}
            >
              去创建 API Key
            </Button>
          </div>
        </Col>
        <Col xs={24} md={8}>
          <div className="onboarding-step">
            <span className="onboarding-step__index">2</span>
            <WalletOutlined
              className="onboarding-step__icon"
              aria-hidden="true"
            />
            <strong>准备账户余额</strong>
            {isOwner ? (
              <>
                <p>余额按实际用量扣费，充值到账后即可开始调用。</p>
                <Button
                  type="primary"
                  ghost
                  size="small"
                  onClick={() => navigate('/recharge')}
                >
                  前往充值
                </Button>
              </>
            ) : (
              <p>余额由租户管理员统一充值，成员共享租户余额。</p>
            )}
          </div>
        </Col>
        <Col xs={24} md={8}>
          <div className="onboarding-step">
            <span className="onboarding-step__index">3</span>
            <RocketOutlined
              className="onboarding-step__icon"
              aria-hidden="true"
            />
            <strong>选择模型并调用</strong>
            <p>在模型广场查看价格与调用示例，复制示例即可发起请求。</p>
            <Button
              type="primary"
              ghost
              size="small"
              onClick={() => navigate('/models')}
            >
              浏览模型广场
            </Button>
          </div>
        </Col>
      </Row>
      <p className="onboarding-card__footnote">
        <ApiOutlined aria-hidden="true" />
        调用完成后，本页将展示请求量、Token、缓存命中与费用趋势。
      </p>
    </Card>
  );
}
