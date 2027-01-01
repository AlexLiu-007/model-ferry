import { useQuery } from '@tanstack/react-query';
import { Alert, Button, Card, Empty, Skeleton, Tag } from 'antd';
import dayjs from 'dayjs';
import { useNavigate } from 'react-router-dom';
import { getAuditLogs } from '../../api/audit';
import { describeApiError } from '../../app/feedback';

const RECENT_ACTIVITY_LIMIT = 6;

const ACTION_LABELS: Record<string, string> = {
  admin_password_changed: '修改管理员密码',
  admin_password_reset: '重置管理员密码',
  admin_seeded: '初始化内置管理员',
  admin_user_created: '创建管理员',
  admin_user_updated: '更新管理员',
  channel_created: '创建渠道',
  channel_deleted: '删除渠道',
  channel_key_created: '创建渠道密钥',
  channel_key_deleted: '删除渠道密钥',
  channel_key_updated: '更新渠道密钥',
  channel_updated: '更新渠道',
  login_failed: '管理员登录失败',
  login_success: '管理员登录成功',
  logout: '管理员退出登录',
  member_invite_accepted: '成员接受邀请',
  member_invite_created: '创建成员邀请',
  member_invite_revoked: '撤销成员邀请',
  member_password_reset: '重置成员密码',
  member_removed: '移除租户成员',
  model_alias_created: '创建模型别名',
  model_alias_deleted: '删除模型别名',
  model_alias_updated: '更新模型别名',
  model_price_created: '创建模型价格',
  model_price_deleted: '删除模型价格',
  model_price_updated: '更新模型价格',
  portal_login_failed: '门户登录失败',
  portal_login_success: '门户登录成功',
  portal_logout: '门户退出登录',
  portal_user_registered: '门户用户注册',
  provider_created: '创建供应商',
  provider_deleted: '删除供应商',
  provider_updated: '更新供应商',
  recharge_approved: '通过充值订单',
  recharge_rejected: '驳回充值订单',
  recharge_submitted: '提交充值订单',
  route_target_created: '创建路由目标',
  route_target_deleted: '删除路由目标',
  route_target_updated: '更新路由目标',
  tenant_created: '创建租户',
  tenant_deleted: '删除租户',
  tenant_disabled: '停用租户',
  tenant_discount_batch_created: '批量创建租户折扣',
  tenant_discount_created: '创建租户折扣',
  tenant_discount_deleted: '删除租户折扣',
  tenant_discount_updated: '更新租户折扣',
  tenant_enabled: '启用租户',
  tenant_owner_password_reset: '重置租户管理员密码',
  tenant_profile_updated: '更新租户资料',
  tenant_registered: '租户注册',
  tenant_updated: '更新租户',
  user_deleted: '删除用户',
  user_updated: '更新用户',
  users_restored: '恢复租户成员',
  virtual_key_approved: '通过 API Key 审批',
  virtual_key_created: '创建 API Key',
  virtual_key_deleted: '删除 API Key',
  virtual_key_rejected: '拒绝 API Key 审批',
  virtual_key_secret_revealed: '查看 API Key 明文',
  virtual_key_updated: '更新 API Key',
  wallet_adjusted: '调整钱包余额'
};

const TARGET_LABELS: Record<string, string> = {
  admin_user: '管理员',
  billing_item: '计费项',
  billing_schedule: '时段方案',
  channel: '渠道',
  channel_key: '渠道密钥',
  config_revision: '配置版本',
  model_alias: '模型',
  model_price: '模型价格',
  model_version: '模型版本',
  provider: '供应商',
  recharge_order: '充值订单',
  route_target: '路由目标',
  setting: '系统设置',
  tenant: '租户',
  tenant_discount: '租户折扣',
  user: '用户',
  virtual_key: 'API Key',
  wallet: '钱包'
};

export function RecentActivityCard() {
  const navigate = useNavigate();
  const activityQuery = useQuery({
    queryKey: ['audit-logs', 'recent'],
    queryFn: () =>
      getAuditLogs({ page: 1, pageSize: RECENT_ACTIVITY_LIMIT })
  });
  const items = activityQuery.data?.items ?? [];
  const error = activityQuery.isError
    ? describeApiError(activityQuery.error, '加载最近活动失败')
    : null;

  return (
    <Card
      className="dashboard-card dashboard-activity"
      title="最近活动"
      extra={
        <Button
          type="link"
          size="small"
          onClick={() => navigate('/audit-logs')}
        >
          查看全部
        </Button>
      }
    >
      {activityQuery.isLoading ? (
        <Skeleton active title={false} paragraph={{ rows: 4 }} />
      ) : error ? (
        <Alert
          type="warning"
          showIcon
          message={error.message}
          description={error.description}
          action={
            <Button
              size="small"
              onClick={() => void activityQuery.refetch()}
            >
              重试
            </Button>
          }
        />
      ) : items.length === 0 ? (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="暂无操作记录"
        />
      ) : (
        <ul className="recent-activity-list">
          {items.map((item) => {
            const targetType = item.target_type
              ? (TARGET_LABELS[item.target_type] ?? item.target_type)
              : null;
            const shortId = item.target_id ? item.target_id.slice(0, 8) : null;
            return (
              <li className="recent-activity-item" key={item.id}>
                <span className="recent-activity-item__dot" aria-hidden="true" />
                <div className="recent-activity-item__body">
                  <div className="recent-activity-item__headline">
                    <span className="recent-activity-item__action">
                      {ACTION_LABELS[item.action] ?? item.action}
                    </span>
                    {targetType && (
                      <Tag
                        bordered={false}
                        className="recent-activity-item__tag"
                      >
                        {targetType}
                      </Tag>
                    )}
                  </div>
                  <span className="recent-activity-item__meta">
                    {item.actor_name || item.actor_type || '系统'}
                    {shortId ? ` · #${shortId}` : ''}
                  </span>
                </div>
                <time
                  className="recent-activity-item__time"
                  dateTime={item.created_at}
                >
                  {dayjs(item.created_at).format('MM-DD HH:mm:ss')}
                </time>
              </li>
            );
          })}
        </ul>
      )}
    </Card>
  );
}
