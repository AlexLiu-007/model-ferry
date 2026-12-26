import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Col,
  Form,
  Input,
  Row,
  Switch,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import {
  DEFAULT_PLATFORM_NAME,
  PLATFORM_NAME_KEY,
  PORTAL_INVITE_KEY,
  PORTAL_REGISTRATION_KEY,
  getSettings,
  patchSettings,
  type SettingsValues
} from '../../api/settings';
import { describeApiError, showApiError } from '../../app/feedback';
import { useAuth } from '../../auth/useAuth';

export function BasicSettingsTab() {
  const { user } = useAuth();
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const isSuperAdmin = user?.role === 'super_admin';

  const [platformName, setPlatformName] = useState(DEFAULT_PLATFORM_NAME);
  const [registrationEnabled, setRegistrationEnabled] = useState(true);
  const [inviteEnabled, setInviteEnabled] = useState(true);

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
      }
    }
  }, [settingsQuery.data]);

  const mutation = useMutation({
    mutationFn: (values: SettingsValues) => patchSettings(values)
  });

  const handleSave = async () => {
    try {
      await mutation.mutateAsync({
        [PLATFORM_NAME_KEY]: platformName.trim(),
        [PORTAL_REGISTRATION_KEY]: registrationEnabled,
        [PORTAL_INVITE_KEY]: inviteEnabled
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
      {!isSuperAdmin && (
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
            disabled={!isSuperAdmin}
            onChange={(event) => setPlatformName(event.target.value)}
          />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} sm={12}>
            <Form.Item label="门户开放注册" htmlFor="settings-registration">
              <Switch
                id="settings-registration"
                checked={registrationEnabled}
                disabled={!isSuperAdmin}
                onChange={setRegistrationEnabled}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item label="门户成员邀请" htmlFor="settings-invite">
              <Switch
                id="settings-invite"
                checked={inviteEnabled}
                disabled={!isSuperAdmin}
                onChange={setInviteEnabled}
              />
            </Form.Item>
          </Col>
        </Row>
        {isSuperAdmin && (
          <Button
            type="primary"
            loading={mutation.isPending}
            disabled={platformName.trim().length === 0}
            onClick={() => void handleSave()}
          >
            保存
          </Button>
        )}
      </Form>
    </div>
  );
}
