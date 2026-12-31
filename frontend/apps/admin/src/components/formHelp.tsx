import { ExclamationCircleOutlined } from '@ant-design/icons';
import type { FormItemProps } from 'antd';
import type { ReactNode } from 'react';

export function formHelp(
  title: ReactNode,
  maxWidth = 420
): FormItemProps['tooltip'] {
  return {
    title: (
      <span
        style={{
          display: 'block',
          whiteSpace: 'pre-line',
          overflowWrap: 'anywhere'
        }}
      >
        {title}
      </span>
    ),
    icon: <ExclamationCircleOutlined aria-label="字段说明" />,
    styles: { root: { maxWidth } }
  };
}
