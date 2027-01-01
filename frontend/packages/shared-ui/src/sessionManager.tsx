import { App, Button, Modal, Popconfirm, Space, Table, Tag } from 'antd';
import { useCallback, useEffect, useState } from 'react';

export interface SessionInfo {
  id: string;
  created_at: string | null;
  expires_at: string | null;
  is_current: boolean;
}

export interface SessionManagerModalProps {
  open: boolean;
  onClose: () => void;
  loadSessions: () => Promise<{ items: SessionInfo[] }>;
  revokeSession: (id: string) => Promise<void>;
  revokeOtherSessions: () => Promise<{ revoked: number }>;
  onCurrentRevoked: () => void;
}

function formatSessionTime(value: string | null): string {
  if (!value) {
    return '—';
  }
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return date.toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai' });
}

export function SessionManagerModal({
  open,
  onClose,
  loadSessions,
  revokeSession,
  revokeOtherSessions,
  onCurrentRevoked
}: SessionManagerModalProps) {
  const { message } = App.useApp();
  const [items, setItems] = useState<SessionInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [revokingOthers, setRevokingOthers] = useState(false);

  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const response = await loadSessions();
      setItems(response.items);
    } catch {
      message.error('加载登录设备失败');
    } finally {
      setLoading(false);
    }
  }, [loadSessions, message]);

  useEffect(() => {
    if (open) {
      void reload();
    }
  }, [open, reload]);

  const handleRevoke = async (session: SessionInfo) => {
    setBusyId(session.id);
    try {
      await revokeSession(session.id);
      if (session.is_current) {
        message.success('当前设备已下线，请重新登录');
        onClose();
        onCurrentRevoked();
        return;
      }
      message.success('设备已下线');
      await reload();
    } catch {
      message.error('下线设备失败');
    } finally {
      setBusyId(null);
    }
  };

  const handleRevokeOthers = async () => {
    setRevokingOthers(true);
    try {
      const response = await revokeOtherSessions();
      message.success(
        response.revoked > 0 ? `已下线其他 ${response.revoked} 个设备` : '没有其他在线设备'
      );
      await reload();
    } catch {
      message.error('下线其他设备失败');
    } finally {
      setRevokingOthers(false);
    }
  };

  return (
    <Modal
      open={open}
      onCancel={onClose}
      title="登录设备"
      width={720}
      footer={
        <Space>
          <Button onClick={onClose}>关闭</Button>
          <Button
            danger
            loading={revokingOthers}
            onClick={() => void handleRevokeOthers()}
          >
            下线其他设备
          </Button>
        </Space>
      }
    >
      <Table<SessionInfo>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={items}
        pagination={false}
        locale={{ emptyText: '暂无在线设备' }}
        columns={[
          {
            title: '会话',
            dataIndex: 'id',
            key: 'id',
            ellipsis: true,
            width: 210
          },
          {
            title: '登录时间',
            dataIndex: 'created_at',
            key: 'created_at',
            width: 170,
            render: (value: string | null) => formatSessionTime(value)
          },
          {
            title: '过期时间',
            dataIndex: 'expires_at',
            key: 'expires_at',
            width: 170,
            render: (value: string | null) => formatSessionTime(value)
          },
          {
            title: '状态',
            key: 'status',
            width: 90,
            render: (_, row) =>
              row.is_current ? <Tag color="success">当前设备</Tag> : <Tag>在线</Tag>
          },
          {
            title: '操作',
            key: 'actions',
            width: 90,
            render: (_, row) => (
              <Popconfirm
                title={row.is_current ? '下线当前设备后将退出登录？' : '确认下线该设备？'}
                onConfirm={() => void handleRevoke(row)}
              >
                <Button
                  type="link"
                  size="small"
                  danger
                  loading={busyId === row.id}
                >
                  下线
                </Button>
              </Popconfirm>
            )
          }
        ]}
      />
    </Modal>
  );
}
