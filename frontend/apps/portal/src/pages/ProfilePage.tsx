import { EditOutlined, LockOutlined, TeamOutlined } from '@ant-design/icons';
import {
  App,
  Button,
  Card,
  Col,
  Descriptions,
  Form,
  Input,
  Modal,
  Row,
  Space,
  Tag
} from 'antd';
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { useNavigate } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import { updateTenantProfileRequest, type PortalMeTenant } from '../api/auth';
import {
  formatWalletBalance,
  formatWalletUpdatedAt,
  getWallet,
  WALLET_QUERY_KEY
} from '../api/wallet';
import { showApiError } from '../app/feedback';
import { useAuth } from '../auth/useAuth';
import { useChangePassword } from '../features/auth/ChangePasswordProvider';
import { hasCompanyInfo } from '../utils/tenant';

const ROLE_LABELS: Record<string, string> = {
  owner: '租户管理员',
  member: '成员'
};

const TENANT_STATUS_LABELS: Record<string, string> = {
  active: '启用',
  disabled: '停用'
};

interface TenantProfileValues {
  name: string;
  slug: string;
  contact_email?: string;
  contact_phone?: string;
}

function TenantProfileModal({
  open,
  tenant,
  saving,
  onCancel,
  onSubmit
}: {
  open: boolean;
  tenant: PortalMeTenant;
  saving: boolean;
  onCancel: () => void;
  onSubmit: (values: TenantProfileValues) => Promise<void>;
}) {
  const [form] = Form.useForm<TenantProfileValues>();
  return (
    <Modal
      open={open}
      title="编辑公司信息"
      okText="保存"
      cancelText="取消"
      confirmLoading={saving}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form<TenantProfileValues>
        form={form}
        layout="vertical"
        requiredMark={false}
        initialValues={{
          name: tenant.name,
          slug: tenant.slug,
          contact_email: tenant.contact_email ?? '',
          contact_phone: tenant.contact_phone ?? ''
        }}
        onFinish={onSubmit}
        preserve={false}
      >
        <Form.Item
          label="公司名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入公司名称' },
            { max: 64, message: '公司名称不能超过 64 个字符' }
          ]}
        >
          <Input maxLength={64} autoComplete="organization" placeholder="如 Acme" />
        </Form.Item>
        <Form.Item
          label="标识（Slug）"
          name="slug"
          rules={[
            { required: true, message: '请输入标识' },
            { min: 2, max: 32, message: '标识长度需为 2-32 位' },
            {
              pattern: /^[a-z0-9][a-z0-9-]*[a-z0-9]$/,
              message: '仅支持小写字母、数字与短横线，且需以字母或数字开头结尾'
            }
          ]}
        >
          <Input maxLength={32} autoComplete="off" placeholder="如 acme" />
        </Form.Item>
        <Form.Item
          label="联系人邮箱"
          name="contact_email"
          rules={[{ pattern: /^\S+@\S+$/, message: '请输入有效的邮箱地址' }]}
        >
          <Input autoComplete="off" placeholder="可选" />
        </Form.Item>
        <Form.Item
          label="联系电话"
          name="contact_phone"
          rules={[{ max: 32, message: '联系电话不能超过 32 个字符' }]}
        >
          <Input maxLength={32} autoComplete="off" placeholder="可选" />
        </Form.Item>
      </Form>
    </Modal>
  );
}

export function ProfilePage() {
  const { user, tenant, refreshMe } = useAuth();
  const { openChangePassword } = useChangePassword();
  const { notification } = App.useApp();
  const navigate = useNavigate();
  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const walletQuery = useQuery({
    queryKey: WALLET_QUERY_KEY,
    queryFn: getWallet,
    staleTime: 0,
    refetchOnWindowFocus: true
  });

  if (!user || !tenant) {
    return null;
  }

  const wallet = walletQuery.data;

  const handleSubmit = async (values: TenantProfileValues) => {
    setSaving(true);
    try {
      await updateTenantProfileRequest({
        name: values.name.trim(),
        slug: values.slug.trim(),
        contact_email: values.contact_email?.trim() || undefined,
        contact_phone: values.contact_phone?.trim() || undefined
      });
      await refreshMe();
      notification.success({ message: '公司信息已更新' });
      setEditing(false);
    } catch (error) {
      showApiError(notification, error, '更新公司信息失败，请稍后重试');
    } finally {
      setSaving(false);
    }
  };

  const isOwner = user.role === 'owner';

  return (
    <PageContainer
      title="个人中心"
      subtitle="管理账号与公司信息，随时掌握账户余额"
      extra={
        isOwner ? (
          <Space>
            <Button
              icon={<EditOutlined aria-hidden="true" />}
              onClick={() => setEditing(true)}
            >
              编辑公司信息
            </Button>
            <Button
              type="primary"
              icon={<TeamOutlined aria-hidden="true" />}
              onClick={() => navigate('/members')}
            >
              成员管理
            </Button>
          </Space>
        ) : undefined
      }
    >
      <Row gutter={[20, 20]} className="profile-layout" align="stretch">
        <Col xs={24} xl={12}>
          <Card
            title={user.role === 'owner' ? '管理员信息' : '用户信息'}
            className="portal-card profile-account-card"
            extra={
              <Button
                type="link"
                size="small"
                icon={<LockOutlined aria-hidden="true" />}
                onClick={openChangePassword}
              >
                修改密码
              </Button>
            }
          >
            <Descriptions column={1} bordered size="middle">
              <Descriptions.Item label="角色">
                <Tag color={isOwner ? 'blue' : 'default'}>
                  {ROLE_LABELS[user.role] ?? user.role}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="显示名称">
                {user.display_name}
              </Descriptions.Item>
              <Descriptions.Item label="邮箱">{user.email}</Descriptions.Item>
              <Descriptions.Item label="密码到期时间">
                {user.password_expiry
                  ? user.password_expiry.expired
                    ? '已过期，请立即修改密码'
                    : `${formatDateTimeShanghai(user.password_expiry.expires_at)}（剩余 ${user.password_expiry.days_remaining} 天）`
                  : '—'}
              </Descriptions.Item>
            </Descriptions>
          </Card>
        </Col>
        <Col xs={24} xl={12}>
          <Card
            title="钱包余额"
            className="portal-card wallet-balance-card"
            extra={
              isOwner ? (
                <Button
                  type="link"
                  size="small"
                  onClick={() => navigate('/recharge')}
                >
                  去充值
                </Button>
              ) : null
            }
          >
            <Descriptions column={1} bordered size="middle">
              <Descriptions.Item label="当前余额">
                {wallet ? formatWalletBalance(wallet) : '—'}
              </Descriptions.Item>
              <Descriptions.Item label="更新时间">
                {wallet ? formatWalletUpdatedAt(wallet.updated_at) : '—'}
              </Descriptions.Item>
            </Descriptions>
          </Card>
        </Col>
      </Row>
      {hasCompanyInfo(tenant) ? (
        <Card title="公司信息" className="portal-card tenant-profile-card">
          <Descriptions column={{ xs: 1, sm: 2 }} bordered size="middle">
            <Descriptions.Item label="公司名称">{tenant.name}</Descriptions.Item>
            <Descriptions.Item label="标识">{tenant.slug}</Descriptions.Item>
            <Descriptions.Item label="联系人邮箱">
              {tenant.contact_email || '—'}
            </Descriptions.Item>
            <Descriptions.Item label="联系电话">
              {tenant.contact_phone || '—'}
            </Descriptions.Item>
            <Descriptions.Item label="租户状态" span={2}>
              <Tag color={tenant.status === 'active' ? 'green' : 'default'}>
                {TENANT_STATUS_LABELS[tenant.status] ?? tenant.status}
              </Tag>
            </Descriptions.Item>
          </Descriptions>
        </Card>
      ) : null}
      <TenantProfileModal
        open={editing}
        tenant={tenant}
        saving={saving}
        onCancel={() => setEditing(false)}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
