import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError } from '@model-ferry/shared-http';
import {
  Alert,
  App,
  Button,
  Popconfirm,
  Space,
  Table,
  Typography,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import {
  createBillingSchedule,
  deleteBillingSchedule,
  listBillingSchedules,
  updateBillingSchedule,
  type BillingSchedule
} from '../../api/billingSchedules';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import {
  ScheduleFormModal,
  type ScheduleFormValues
} from './ScheduleFormModal';

const formatMultiplier = (multiplierBp: number): string => {
  if (!Number.isFinite(multiplierBp)) {
    return '--';
  }
  const value = (multiplierBp / 10000)
    .toFixed(4)
    .replace(/0+$/, '')
    .replace(/\.$/, '');
  return `×${value}`;
};

export function SchedulesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canManage = can('schedule:manage');
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<BillingSchedule | null>(null);

  const listQuery = useQuery({
    queryKey: ['billing-schedules'],
    queryFn: listBillingSchedules
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: BillingSchedule | null;
      values: ScheduleFormValues;
    }) =>
      record
        ? updateBillingSchedule(record.id, values)
        : createBillingSchedule(values)
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteBillingSchedule(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['billing-schedules'] });
    await queryClient.invalidateQueries({ queryKey: ['model-prices'] });
  };

  const handleSubmit = async (values: ScheduleFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '时段规则已更新' : '时段规则已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      if (error instanceof ApiError && error.code === 'schedule_name_exists') {
        notification.error({
          message: '时段规则名称已存在',
          description: '请更换规则名称后重试'
        });
        return;
      }
      showApiError(
        notification,
        error,
        editing ? '更新时段规则失败' : '创建时段规则失败'
      );
    }
  };

  const handleDelete = async (record: BillingSchedule) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '时段规则已删除' });
      await invalidate();
    } catch (error) {
      if (error instanceof ApiError && error.code === 'schedule_in_use') {
        notification.error({
          message: '时段规则使用中，无法删除',
          description: `该时段规则正被 ${record.used_by_count} 个模型价格使用，请先在模型价格中停用该规则`
        });
        return;
      }
      showApiError(notification, error, '删除时段规则失败');
    }
  };

  const columns: TableProps<BillingSchedule>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    { title: '时区', dataIndex: 'timezone', key: 'timezone' },
    {
      title: '规则摘要',
      key: 'rules',
      render: (_, record) => {
        const rules = record.rules ?? [];
        const detail = rules
          .map(
            (rule) =>
              `${rule.key || '默认'} ${formatMultiplier(rule.multiplier_bp)}`
          )
          .join(' / ');
        return (
          <div>
            <div>{rules.length} 条规则</div>
            {detail && (
              <Typography.Text type="secondary">{detail}</Typography.Text>
            )}
          </div>
        );
      }
    },
    {
      title: '使用模型数',
      dataIndex: 'used_by_count',
      key: 'used_by_count',
      render: (value: number | undefined) => value ?? 0
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '--'
    }
  ];

  if (canManage) {
    columns.push({
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => {
              setEditing(record);
              setFormOpen(true);
            }}
          >
            编辑
          </Button>
          <Popconfirm
            title={`确认删除时段规则「${record.name}」？`}
            description="被模型价格引用时无法删除"
            okText="删除"
            cancelText="取消"
            okButtonProps={{ danger: true }}
            onConfirm={() => handleDelete(record)}
          >
            <Button type="link" size="small" danger>
              删除
            </Button>
          </Popconfirm>
        </Space>
      )
    });
  }

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载时段规则列表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar">
        <Typography.Text type="secondary">
          管理全局命名时段规则，模型价格可选择启用其中一条
        </Typography.Text>
        {canManage ? (
          <Button
            type="primary"
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            新建时段规则
          </Button>
        ) : (
          <Typography.Text type="secondary">
            仅超级管理员可维护时段规则
          </Typography.Text>
        )}
      </div>
      {listError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<BillingSchedule>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无时段规则' }}
        pagination={false}
      />
      <ScheduleFormModal
        open={formOpen}
        record={editing}
        submitting={saveMutation.isPending}
        disabled={!canManage}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </div>
  );
}
