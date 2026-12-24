import type { ChannelStatus, PriorityGroup } from '../../api/channels';

export const CHANNEL_STATUS_LABELS = {
  active: '启用',
  disabled: '停用'
} as const;

export const STATUS_OPTIONS: { label: string; value: ChannelStatus }[] = [
  { label: CHANNEL_STATUS_LABELS.active, value: 'active' },
  { label: CHANNEL_STATUS_LABELS.disabled, value: 'disabled' }
];

export const PRIORITY_GROUP_LABELS = {
  primary: 'primary',
  fallback: 'fallback'
} as const;

export const PRIORITY_GROUP_OPTIONS: {
  label: string;
  value: PriorityGroup;
}[] = [
  { label: 'primary（主用）', value: 'primary' },
  { label: 'fallback（备用）', value: 'fallback' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
