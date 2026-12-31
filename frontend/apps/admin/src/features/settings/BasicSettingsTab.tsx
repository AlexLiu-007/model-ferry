import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Switch,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import {
  DEFAULT_PLATFORM_NAME,
  DEFAULT_PLATFORM_RPM_LIMIT,
  DEFAULT_PLATFORM_TPM_LIMIT,
  PLATFORM_DEFAULT_RPM_LIMIT_KEY,
  PLATFORM_DEFAULT_TPM_LIMIT_KEY,
  PLATFORM_NAME_KEY,
  PLATFORM_RATE_LIMIT_ENABLED_KEY,
  PORTAL_INVITE_KEY,
  PORTAL_REGISTRATION_KEY,
  RECHARGE_ACCOUNT_NAME_KEY,
  RECHARGE_ACCOUNT_NAME_MAX,
  RECHARGE_ACCOUNT_NUMBER_KEY,
  RECHARGE_ACCOUNT_NUMBER_MAX,
  RECHARGE_BANK_NAME_KEY,
  RECHARGE_BANK_NAME_MAX,
  RECHARGE_INSTRUCTIONS_KEY,
  RECHARGE_INSTRUCTIONS_MAX,
  getSettings,
  patchSettings,
  type SettingsValues
} from '../../api/settings';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';

export function BasicSettingsTab() {
  const { can } = usePermissions();
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const canManage = can('settings:manage');

  const [platformName, setPlatformName] = useState(DEFAULT_PLATFORM_NAME);
  const [registrationEnabled, setRegistrationEnabled] = useState(true);
  const [inviteEnabled, setInviteEnabled] = useState(true);
  const [platformRateLimitEnabled, setPlatformRateLimitEnabled] =
    useState(true);
  const [platformDefaultRpm, setPlatformDefaultRpm] = useState<number | null>(
    DEFAULT_PLATFORM_RPM_LIMIT
  );
  const [platformDefaultTpm, setPlatformDefaultTpm] = useState<number | null>(
    DEFAULT_PLATFORM_TPM_LIMIT
  );
  const [rechargeAccountName, setRechargeAccountName] = useState('');
  const [rechargeBankName, setRechargeBankName] = useState('');
  const [rechargeAccountNumber, setRechargeAccountNumber] = useState('');
  const [rechargeInstructions, setRechargeInstructions] = useState('');

  const settingsQuery = useQuery({
    queryKey: ['settings'],
    queryFn: getSettings
  });

  useEffect(() => {
    const items = settingsQuery.data?.items;
    if (!items) {
      return;
    }
    for (const item of items) {
      if (item.key === PLATFORM_NAME_KEY && typeof item.value === 'string') {
        setPlatformName(item.value);
      } else if (
        item.key === PORTAL_REGISTRATION_KEY &&
        typeof item.value === 'boolean'
      ) {
        setRegistrationEnabled(item.value);
      } else if (
        item.key === PORTAL_INVITE_KEY &&
        typeof item.value === 'boolean'
      ) {
        setInviteEnabled(item.value);
      } else if (
        item.key === PLATFORM_RATE_LIMIT_ENABLED_KEY &&
        typeof item.value === 'boolean'
      ) {
        setPlatformRateLimitEnabled(item.value);
      } else if (
        item.key === PLATFORM_DEFAULT_RPM_LIMIT_KEY &&
        typeof item.value === 'number'
      ) {
        setPlatformDefaultRpm(item.value);
      } else if (
        item.key === PLATFORM_DEFAULT_TPM_LIMIT_KEY &&
        typeof item.value === 'number'
      ) {
        setPlatformDefaultTpm(item.value);
      } else if (
        item.key === RECHARGE_ACCOUNT_NAME_KEY &&
        typeof item.value === 'string'
      ) {
        setRechargeAccountName(item.value);
      } else if (
        item.key === RECHARGE_BANK_NAME_KEY &&
        typeof item.value === 'string'
      ) {
        setRechargeBankName(item.value);
      } else if (
        item.key === RECHARGE_ACCOUNT_NUMBER_KEY &&
        typeof item.value === 'string'
      ) {
        setRechargeAccountNumber(item.value);
      } else if (
        item.key === RECHARGE_INSTRUCTIONS_KEY &&
        typeof item.value === 'string'
      ) {
        setRechargeInstructions(item.value);
      }
    }
  }, [settingsQuery.data]);

  const mutation = useMutation({
    mutationFn: (values: SettingsValues) => patchSettings(values)
  });

  const handleSave = async () => {
    if (
      platformDefaultRpm === null ||
      platformDefaultTpm === null ||
      platformDefaultRpm < 1 ||
      platformDefaultTpm < 1
    ) {
      return;
    }
    if (
      rechargeAccountName.trim().length > RECHARGE_ACCOUNT_NAME_MAX ||
      rechargeBankName.trim().length > RECHARGE_BANK_NAME_MAX ||
      rechargeAccountNumber.trim().length > RECHARGE_ACCOUNT_NUMBER_MAX ||
      rechargeInstructions.trim().length > RECHARGE_INSTRUCTIONS_MAX
    ) {
      notification.error({ message: '充值收款信息超出长度限制' });
      return;
    }
    try {
      await mutation.mutateAsync({
        [PLATFORM_NAME_KEY]: platformName.trim(),
        [PORTAL_REGISTRATION_KEY]: registrationEnabled,
        [PORTAL_INVITE_KEY]: inviteEnabled,
        [PLATFORM_RATE_LIMIT_ENABLED_KEY]: platformRateLimitEnabled,
        [PLATFORM_DEFAULT_RPM_LIMIT_KEY]: platformDefaultRpm,
        [PLATFORM_DEFAULT_TPM_LIMIT_KEY]: platformDefaultTpm,
        [RECHARGE_ACCOUNT_NAME_KEY]: rechargeAccountName.trim(),
        [RECHARGE_BANK_NAME_KEY]: rechargeBankName.trim(),
        [RECHARGE_ACCOUNT_NUMBER_KEY]: rechargeAccountNumber.trim(),
        [RECHARGE_INSTRUCTIONS_KEY]: rechargeInstructions.trim()
      });
      notification.success({ message: '系统设置已保存' });
      await queryClient.invalidateQueries({ queryKey: ['settings'] });
    } catch (error) {
      showApiError(notification, error, '保存系统设置失败');
    }
  };

  const settingsError = settingsQuery.isError
    ? describeApiError(settingsQuery.error, '加载系统设置失败')
    : null;

  return (
    <div className="settings-basic">
      {settingsError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={settingsError.message}
          description={settingsError.description}
        />
      )}
      {!canManage && (
        <Typography.Paragraph className="settings-permission-note" type="secondary">
          仅超级管理员可修改
        </Typography.Paragraph>
      )}
      <Form layout="vertical" className="settings-form">
        <Form.Item label="平台名称" htmlFor="settings-platform-name">
          <Input
            id="settings-platform-name"
            maxLength={64}
            showCount
            value={platformName}
            disabled={!canManage}
            onChange={(event) => setPlatformName(event.target.value)}
          />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} sm={12}>
            <Form.Item label="门户开放注册" htmlFor="settings-registration">
              <Switch
                id="settings-registration"
                checked={registrationEnabled}
                disabled={!canManage}
                onChange={setRegistrationEnabled}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="门户成员邀请" htmlFor="settings-invite">
              <Switch
                id="settings-invite"
                checked={inviteEnabled}
                disabled={!canManage}
                onChange={setInviteEnabled}
              />
            </Form.Item>
          </Col>
        </Row>
        <div className="settings-rate-limit">
          <Typography.Title level={5} className="settings-section-title">
            平台限流配置
          </Typography.Title>
          <Typography.Paragraph type="secondary" className="settings-section-note">
            开关打开且请求未命中「租户限流」规则时，使用平台默认限流（对租户下
            所有 Key 聚合生效）；开关关闭且未命中规则时不限流。租户/租户+模型
            规则在「定价与限流 → 租户限流」维护，命中后整组采用规则配置。
          </Typography.Paragraph>
          <Row gutter={16} align="bottom">
            <Col xs={24} sm={8}>
              <Form.Item
                label="启用平台默认限流"
                htmlFor="settings-platform-rate-limit-enabled"
              >
                <Switch
                  id="settings-platform-rate-limit-enabled"
                  checked={platformRateLimitEnabled}
                  disabled={!canManage}
                  onChange={setPlatformRateLimitEnabled}
                />
              </Form.Item>
            </Col>
            <Col xs={24} sm={8}>
              <Form.Item
                label="默认 RPM（次/分钟）"
                htmlFor="settings-platform-default-rpm"
              >
                <InputNumber
                  id="settings-platform-default-rpm"
                  min={1}
                  max={1_000_000}
                  precision={0}
                  style={{ width: '100%' }}
                  value={platformDefaultRpm}
                  disabled={!canManage}
                  onChange={setPlatformDefaultRpm}
                />
              </Form.Item>
            </Col>
            <Col xs={24} sm={8}>
              <Form.Item
                label="默认 TPM（Token/分钟）"
                htmlFor="settings-platform-default-tpm"
              >
                <InputNumber
                  id="settings-platform-default-tpm"
                  min={1}
                  max={1_000_000_000}
                  precision={0}
                  style={{ width: '100%' }}
                  value={platformDefaultTpm}
                  disabled={!canManage}
                  onChange={setPlatformDefaultTpm}
                />
              </Form.Item>
            </Col>
          </Row>
        </div>
        <div className="settings-recharge">
          <Typography.Title level={5} className="settings-section-title">
            充值收款信息
          </Typography.Title>
          <Typography.Paragraph type="secondary" className="settings-section-note">
            展示在门户充值页面，供租户线下转账时参考。
          </Typography.Paragraph>
          <Form.Item label="收款户名" htmlFor="settings-recharge-account-name">
            <Input
              id="settings-recharge-account-name"
              maxLength={RECHARGE_ACCOUNT_NAME_MAX}
              showCount
              value={rechargeAccountName}
              disabled={!canManage}
              onChange={(event) => setRechargeAccountName(event.target.value)}
            />
          </Form.Item>
          <Form.Item label="开户行" htmlFor="settings-recharge-bank-name">
            <Input
              id="settings-recharge-bank-name"
              maxLength={RECHARGE_BANK_NAME_MAX}
              showCount
              value={rechargeBankName}
              disabled={!canManage}
              onChange={(event) => setRechargeBankName(event.target.value)}
            />
          </Form.Item>
          <Form.Item label="收款账号" htmlFor="settings-recharge-account-number">
            <Input
              id="settings-recharge-account-number"
              maxLength={RECHARGE_ACCOUNT_NUMBER_MAX}
              showCount
              value={rechargeAccountNumber}
              disabled={!canManage}
              onChange={(event) => setRechargeAccountNumber(event.target.value)}
            />
          </Form.Item>
          <Form.Item label="充值说明" htmlFor="settings-recharge-instructions">
            <Input.TextArea
              id="settings-recharge-instructions"
              maxLength={RECHARGE_INSTRUCTIONS_MAX}
              showCount
              rows={3}
              value={rechargeInstructions}
              disabled={!canManage}
              onChange={(event) => setRechargeInstructions(event.target.value)}
            />
          </Form.Item>
        </div>
        {canManage && (
          <Button
            type="primary"
            loading={mutation.isPending}
            disabled={
              platformName.trim().length === 0 ||
              platformDefaultRpm === null ||
              platformDefaultTpm === null
            }
            onClick={() => void handleSave()}
          >
            保存
          </Button>
        )}
      </Form>
    </div>
  );
}
