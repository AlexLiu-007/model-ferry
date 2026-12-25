import { useQuery } from '@tanstack/react-query';
import { Alert, Button, Checkbox, Modal, Space, Tag, Typography } from 'antd';
import { useEffect, useState } from 'react';
import { listDisabledTenantUsers, type TenantRecord } from '../../api/tenants';
import { describeApiError } from '../../app/feedback';
import { tenantDisplayName } from '../../utils/tenant';

const { Text } = Typography;

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
};

export interface EnableTenantModalProps {
  tenant: TenantRecord | null;
  open: boolean;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (restoreUserIds: string[]) => void;
}

export function EnableTenantModal({
  tenant,
  open,
  submitting,
  onCancel,
  onSubmit
}: EnableTenantModalProps) {
  const [selected, setSelected] = useState<string[]>([]);

  const disabledUsersQuery = useQuery({
    queryKey: ['tenant-disabled-users', tenant?.id],
    queryFn: () => listDisabledTenantUsers(tenant?.id ?? ''),
    enabled: open && tenant !== null
  });

  const items = disabledUsersQuery.data?.items;

  useEffect(() => {
    if (!open) {
      setSelected([]);
      return;
    }
    setSelected(
      (items ?? [])
        .filter((item) => item.disabled_reason === 'tenant_disabled')
        .map((item) => item.id)
    );
  }, [open, tenant?.id, items]);

  const toggle = (id: string, checked: boolean) => {
    setSelected((current) => {
      if (checked) {
        return current.includes(id) ? current : [...current, id];
      }
      return current.filter((value) => value !== id);
    });
  };

  const error = disabledUsersQuery.isError
    ? describeApiError(disabledUsersQuery.error, '加载被禁用成员失败')
    : null;

  return (
    <Modal
      open={open}
      title={
        tenant
          ? `启用租户「${tenantDisplayName(tenant.name, tenant.slug)}」`
          : '启用租户'
      }
      okText="确认启用"
      cancelText="取消"
      confirmLoading={submitting}
      okButtonProps={{
        disabled: submitting || disabledUsersQuery.isLoading
      }}
      cancelButtonProps={{ disabled: submitting }}
      closable={!submitting}
      maskClosable={!submitting}
      onOk={() => onSubmit(selected)}
      onCancel={onCancel}
      destroyOnHidden
    >
      {error && (
        <Alert
          type="error"
          showIcon
          message={error.message}
          description={error.description}
          className="admin-users-error"
        />
      )}
      {disabledUsersQuery.isLoading ? (
        <Text type="secondary">正在加载被禁用的成员…</Text>
      ) : (items ?? []).length === 0 ? (
        <Text type="secondary">该租户当前没有被禁用的成员。</Text>
      ) : (
        <Space direction="vertical" size="small" style={{ width: '100%' }}>
          <Space>
            <Button
              size="small"
              onClick={() => setSelected((items ?? []).map((item) => item.id))}
            >
              全选
            </Button>
            <Button size="small" onClick={() => setSelected([])}>
              清空
            </Button>
            <Text type="secondary">已选 {selected.length} 人</Text>
          </Space>
          {(items ?? []).map((item) => {
            const tenantDisabled = item.disabled_reason === 'tenant_disabled';
            return (
              <Checkbox
                key={item.id}
                checked={selected.includes(item.id)}
                onChange={(event) => toggle(item.id, event.target.checked)}
              >
                <Space size="small" wrap>
                  <span>{item.email}</span>
                  <Text type="secondary">{item.display_name}</Text>
                  <Tag color={item.role === 'owner' ? 'blue' : 'default'}>
                    {ROLE_LABELS[item.role] ?? item.role}
                  </Tag>
                  <Tag color={tenantDisabled ? 'orange' : 'default'}>
                    {tenantDisabled ? '租户禁用连带' : '手动禁用'}
                  </Tag>
                </Space>
              </Checkbox>
            );
          })}
        </Space>
      )}
    </Modal>
  );
}
