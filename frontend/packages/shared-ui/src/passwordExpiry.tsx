import { Alert, Button } from 'antd';

export interface PasswordExpiryInfo {
  expires_at: string;
  days_remaining: number;
  expired: boolean;
  reminder_due: boolean;
  must_change: boolean;
  change_required: boolean;
}

export interface PasswordExpiryAlertProps {
  expiry?: PasswordExpiryInfo | null;
  onChangePassword: () => void;
}

function formatExpiry(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  const parts = new Intl.DateTimeFormat('zh-CN', {
    timeZone: 'Asia/Shanghai',
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false
  }).formatToParts(date);
  const read = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((part) => part.type === type)?.value ?? '';
  return `${read('year')}-${read('month')}-${read('day')} ${read('hour')}:${read('minute')}`;
}

export function PasswordExpiryAlert({
  expiry,
  onChangePassword
}: PasswordExpiryAlertProps) {
  if (!expiry || (!expiry.reminder_due && !expiry.change_required)) {
    return null;
  }
  const mustChange = expiry.must_change && !expiry.expired;
  const level = expiry.expired || expiry.must_change ? 'error' : 'warning';
  const title = expiry.expired
    ? '密码已过期，请立即修改密码'
    : mustChange
      ? '您的密码已被重置，请立即修改密码'
      : `密码将于 ${formatExpiry(expiry.expires_at)} 到期（剩余 ${expiry.days_remaining} 天）`;
  const description = expiry.expired
    ? '密码有效期已结束，请修改密码后再继续使用。'
    : mustChange
      ? '当前密码由管理员重置，首次登录后需修改密码。'
      : '默认密码有效期为 30 天，请及时修改密码。';

  return (
    <Alert
      className="mf-password-expiry-alert"
      type={level}
      showIcon
      style={{ marginBottom: 16 }}
      message={title}
      description={description}
      action={
        <Button size="small" type="primary" onClick={onChangePassword}>
          修改密码
        </Button>
      }
    />
  );
}
