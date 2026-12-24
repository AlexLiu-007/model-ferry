import { TeamOutlined } from '@ant-design/icons';
import { Button, Card, Descriptions, Tag } from 'antd';
import { useNavigate } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';
import { useAuth } from '../auth/useAuth';

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
};

const TENANT_STATUS_LABELS: Record<string, string> = {
  active: '启用',
  disabled: '停用'
};

export function HomePage() {
  const { user, tenant } = useAuth();
  const navigate = useNavigate();

  if (!user || !tenant) {
    return null;
  }

  return (
    <PageContainer
      title="租户概览"
      subtitle="查看当前租户与账号信息"
      extra={
        user.role === 'owner' ? (
          <Button
            type="primary"
            icon={<TeamOutlined aria-hidden="true" />}
            onClick={() => navigate('/members')}
          >
            成员管理
          </Button>
        ) : undefined
      }
    >
      <Card>
        <Descriptions column={1} bordered size="middle">
          <Descriptions.Item label="租户名称">{tenant.name}</Descriptions.Item>
          <Descriptions.Item label="租户标识">{tenant.slug}</Descriptions.Item>
          <Descriptions.Item label="租户状态">
            <Tag color={tenant.status === 'active' ? 'green' : 'default'}>
              {TENANT_STATUS_LABELS[tenant.status] ?? tenant.status}
            </Tag>
          </Descriptions.Item>
          <Descriptions.Item label="角色">
            <Tag color={user.role === 'owner' ? 'blue' : 'default'}>
              {ROLE_LABELS[user.role] ?? user.role}
            </Tag>
          </Descriptions.Item>
          <Descriptions.Item label="显示名称">{user.display_name}</Descriptions.Item>
          <Descriptions.Item label="邮箱">{user.email}</Descriptions.Item>
        </Descriptions>
      </Card>
    </PageContainer>
  );
}
