import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Card,
  Descriptions,
  Select,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import dayjs from 'dayjs';
import { useState } from 'react';
import {
  CONFIG_TABLE_OPTIONS,
  getConfigRevisions,
  getConfigRevisionsLatest,
  type ConfigRevisionItem
} from '../../api/settings';
import { describeApiError } from '../../app/feedback';

const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

const OP_META: Record<string, { label: string; color: string }> = {
  insert: { label: '新增', color: 'green' },
  update: { label: '更新', color: 'blue' },
  delete: { label: '删除', color: 'red' }
};

export function ConfigRevisionsTab() {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [tableName, setTableName] = useState<string | undefined>(undefined);

  const latestQuery = useQuery({
    queryKey: ['config-revisions', 'latest'],
    queryFn: getConfigRevisionsLatest
  });

  const listQuery = useQuery({
    queryKey: ['config-revisions', page, pageSize, tableName],
    queryFn: () =>
      getConfigRevisions({
        table_name: tableName,
        page,
        pageSize
      })
  });

  const columns: TableProps<ConfigRevisionItem>['columns'] = [
    {
      title: '版本',
      dataIndex: 'id',
      key: 'id',
      width: 90
    },
    {
      title: '配置表',
      dataIndex: 'table_name',
      key: 'table_name'
    },
    {
      title: '操作',
      dataIndex: 'op',
      key: 'op',
      width: 90,
      render: (value: string) => {
        const meta = OP_META[value];
        return meta ? <Tag color={meta.color}>{meta.label}</Tag> : value;
      }
    },
    {
      title: '摘要',
      dataIndex: 'summary',
      key: 'summary',
      ellipsis: true
    },
    {
      title: '创建时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 180,
      render: (value: string) => dayjs(value).format('YYYY-MM-DD HH:mm:ss')
    }
  ];

  const latestError = latestQuery.isError
    ? describeApiError(latestQuery.error, '加载最新配置版本失败')
    : null;
  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载配置版本失败')
    : null;
  const latest = latestQuery.data;

  return (
    <div className="settings-revisions">
      <Alert
        className="settings-phase-note"
        type="info"
        showIcon
        message="网关节点未接入（Phase 3）"
      />
      <Card title="最新配置版本" size="small" className="settings-latest-card">
        {latestError && (
          <Alert
            type="error"
            showIcon
            message={latestError.message}
            description={latestError.description}
          />
        )}
        {!latestError &&
          (latest && latest.revision > 0 ? (
            <Descriptions size="small" column={2}>
              <Descriptions.Item label="版本">{latest.revision}</Descriptions.Item>
              <Descriptions.Item label="配置表">
                {latest.table_name ?? '—'}
              </Descriptions.Item>
              <Descriptions.Item label="摘要">
                {latest.summary ?? '—'}
              </Descriptions.Item>
              <Descriptions.Item label="创建时间">
                {latest.created_at
                  ? dayjs(latest.created_at).format('YYYY-MM-DD HH:mm:ss')
                  : '—'}
              </Descriptions.Item>
            </Descriptions>
          ) : (
            <Typography.Text type="secondary">暂无配置版本</Typography.Text>
          ))}
      </Card>
      <div className="admin-users-toolbar usage-toolbar settings-revisions-toolbar">
        <Select
          allowClear
          value={tableName}
          placeholder="配置表"
          aria-label="筛选配置表"
          options={CONFIG_TABLE_OPTIONS}
          onChange={(value) => {
            setTableName(value);
            setPage(1);
          }}
        />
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
      <Table<ConfigRevisionItem>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无配置版本' }}
        scroll={{ x: 900 }}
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
    </div>
  );
}
