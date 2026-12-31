import { Descriptions, Drawer } from 'antd';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import type { AuditLogItem } from '../../api/audit';

interface AuditLogDetailDrawerProps {
  item: AuditLogItem | null;
  onClose: () => void;
}

export function AuditLogDetailDrawer({
  item,
  onClose
}: AuditLogDetailDrawerProps) {
  return (
    <Drawer
      open={item !== null}
      title={item ? `审计详情 · ${item.action}` : '审计详情'}
      width={720}
      onClose={onClose}
      destroyOnHidden
    >
      {item && (
        <Descriptions bordered size="small" column={2}>
          <Descriptions.Item label="时间" span={2}>
            {formatDateTimeShanghai(item.created_at)}
          </Descriptions.Item>
          <Descriptions.Item label="操作者">
            {item.actor_name || item.actor_type || '—'}
          </Descriptions.Item>
          <Descriptions.Item label="操作者 ID">
            {item.actor_id ?? '—'}
          </Descriptions.Item>
          <Descriptions.Item label="动作">{item.action}</Descriptions.Item>
          <Descriptions.Item label="对象类型">
            {item.target_type ?? '—'}
          </Descriptions.Item>
          <Descriptions.Item label="对象 ID">
            {item.target_id ?? '—'}
          </Descriptions.Item>
          <Descriptions.Item label="来源 IP">
            {item.ip_address ?? '—'}
          </Descriptions.Item>
          <Descriptions.Item label="请求 ID" span={2}>
            {item.request_id ?? '—'}
          </Descriptions.Item>
          <Descriptions.Item label="详情" span={2}>
            <pre className="usage-json">
              {JSON.stringify(item.detail ?? null, null, 2)}
            </pre>
          </Descriptions.Item>
        </Descriptions>
      )}
    </Drawer>
  );
}
