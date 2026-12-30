import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  DatePicker,
  Input,
  Select,
  Table,
  type TableProps
} from 'antd';
import dayjs, { type Dayjs } from 'dayjs';
import utc from 'dayjs/plugin/utc';
import { useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { getAuditLogs, type AuditLogItem } from '../../api/audit';
import { describeApiError } from '../../app/feedback';
import { AuditLogDetailDrawer } from './AuditLogDetailDrawer';

dayjs.extend(utc);

const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

const ACTOR_TYPE_OPTIONS = [
  { value: 'admin', label: '管理员' },
  { value: 'system', label: '系统' },
  { value: 'anonymous', label: '匿名' }
];

export function AuditLogsPage() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [actionText, setActionText] = useState('');
  const [action, setAction] = useState('');
  const [targetTypeText, setTargetTypeText] = useState('');
  const [targetType, setTargetType] = useState('');
  const [actorType, setActorType] = useState<string | undefined>(undefined);
  const [range, setRange] = useState<[Dayjs, Dayjs] | null>(null);
  const [selected, setSelected] = useState<AuditLogItem | null>(null);

  const from = range
    ? dayjs.utc(range[0].format('YYYY-MM-DD')).startOf('day').toISOString()
    : undefined;
  const to = range
    ? dayjs.utc(range[1].format('YYYY-MM-DD')).endOf('day').toISOString()
    : undefined;

  const applyFilters = () => {
    setAction(actionText.trim());
    setTargetType(targetTypeText.trim());
    setPage(1);
  };

  const listQuery = useQuery({
    queryKey: [
      'audit-logs',
      page,
      pageSize,
      action,
      targetType,
      actorType,
      from,
      to
    ],
    queryFn: () =>
      getAuditLogs({
        action: action || undefined,
        target_type: targetType || undefined,
        actor_type: actorType,
        from,
        to,
        page,
        pageSize
      })
  });

  const columns: TableProps<AuditLogItem>['columns'] = [
    {
      title: '时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 180,
      render: (value: string) =>
        value ? dayjs(value).format('YYYY-MM-DD HH:mm:ss') : '—'
    },
    {
      title: '操作者',
      key: 'actor',
      ellipsis: true,
      render: (_, record) => record.actor_name || record.actor_type || '—'
    },
    {
      title: '动作',
      dataIndex: 'action',
      key: 'action',
      ellipsis: true
    },
    {
      title: '对象',
      key: 'target',
      ellipsis: true,
      render: (_, record) =>
        record.target_type || record.target_id
          ? `${record.target_type ?? '—'}:${record.target_id ?? '—'}`
          : '—'
    },
    {
      title: 'IP',
      dataIndex: 'ip_address',
      key: 'ip_address',
      width: 160,
      render: (value: string | null) => value ?? '—'
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载审计日志失败')
    : null;

  return (
    <PageContainer
      title="审计日志"
      subtitle="查询管理员与系统操作记录，点击行查看详情"
    >
      <div className="admin-users-toolbar usage-toolbar">
        <Input
          allowClear
          value={actionText}
          onChange={(event) => setActionText(event.target.value)}
          onPressEnter={applyFilters}
          placeholder="动作，如 login_success"
          aria-label="筛选动作"
        />
        <Input
          allowClear
          value={targetTypeText}
          onChange={(event) => setTargetTypeText(event.target.value)}
          onPressEnter={applyFilters}
          placeholder="对象类型，如 admin"
          aria-label="筛选对象类型"
        />
        <Select
          allowClear
          value={actorType}
          placeholder="操作者类型"
          aria-label="筛选操作者类型"
          options={ACTOR_TYPE_OPTIONS}
          onChange={(value) => {
            setActorType(value);
            setPage(1);
          }}
        />
        <DatePicker.RangePicker
          value={range}
          onChange={(dates) => {
            if (dates && dates[0] && dates[1]) {
              setRange([dates[0], dates[1]]);
            } else {
              setRange(null);
            }
            setPage(1);
          }}
        />
        <Button type="primary" onClick={applyFilters}>
          查询
        </Button>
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
      <Table<AuditLogItem>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无审计记录' }}
        scroll={{ x: 1080 }}
        onRow={(record) => ({
          onClick: () => setSelected(record)
        })}
        pagination={{
          current: page,
          pageSize,
          total: listQuery.data?.total ?? 0,
          showSizeChanger: true,
          pageSizeOptions: PAGE_SIZE_OPTIONS,
          showTotal: (total) => `共 ${total} 条`,
          onChange: (nextPage, nextPageSize) => {
            if (nextPageSize !== pageSize) {
              setPageSize(nextPageSize);
              setPage(1);
            } else {
              setPage(nextPage);
            }
          }
        }}
      />
      <AuditLogDetailDrawer
        item={selected}
        onClose={() => setSelected(null)}
      />
    </PageContainer>
  );
}
