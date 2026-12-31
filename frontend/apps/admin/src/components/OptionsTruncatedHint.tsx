import { Alert } from 'antd';
import type { CSSProperties } from 'react';
import { FULL_OPTIONS_MAX_ITEMS } from '../api/options';

interface OptionsTruncatedHintProps {
  truncated?: boolean;
  message?: string;
  style?: CSSProperties;
}

export function OptionsTruncatedHint({
  truncated,
  message = `选项数量超过 ${FULL_OPTIONS_MAX_ITEMS} 条，当前仅加载前 ${FULL_OPTIONS_MAX_ITEMS} 条，请缩小范围后重试`,
  style
}: OptionsTruncatedHintProps) {
  if (!truncated) {
    return null;
  }
  return (
    <Alert
      type="warning"
      showIcon
      className="admin-options-truncated-hint"
      style={{ marginBottom: 12, ...style }}
      message={message}
    />
  );
}
