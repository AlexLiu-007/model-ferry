import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Input,
  Popconfirm,
  Select,
  Space,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useState } from 'react';
import {
  createGroup,
  deleteGroup,
  listGroups,
  updateGroup,
  type GroupStatus,
  type GroupSummary
} from '../../api/groups';
import { describeApiError, showApiError } from '../../app/feedback';
import { GroupFormModal, type GroupFormValues } from './GroupFormModal';
import {
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS,
  formatMultiplier
} from './constants';

export function GroupsTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<GroupStatus | undefined>(undefined);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<GroupSummary | null>(null);

  const listQuery = useQuery({
    queryKey: ['groups', page, pageSize, keyword, status],
    queryFn: () => listGroups({ page, pageSize, keyword, status })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: GroupSummary | null;
      values: GroupFormValues;
    }) => {
      const input = {
        name: values.name.trim(),
        multiplier_bp: Math.round(values.multiplier * 10000),
        description: (values.description ?? '').trim(),
        status: values.status
      };
      return record ? updateGroup(record.id, input) : createGroup(input);
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteGroup(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['groups'] });
  };

  const handleSubmit = async (values: GroupFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '分组已更新' : '分组已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新分组失败' : '创建分组失败'
      );
    }
  };

  const handleDelete = async (record: GroupSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '分组已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除分组失败');
    }
  };

  const columns: TableProps<GroupSummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    {
      title: '倍率',
      dataIndex: 'multiplier_bp',
      key: 'multiplier_bp',
      render: (value: number) => formatMultiplier(value)
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: GroupStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    {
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
            title="确认删除该分组？"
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
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载分组列表失败')
    : null;

  return (
    <div>
      <div className="admin-users-toolbar">
        <Input.Search
          allowClear
          value={searchText}
          onChange={(event) => setSearchText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索分组名称或描述"
          aria-label="搜索分组"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选分组状态"
          options={STATUS_OPTIONS}
          onChange={(value) => {
            setStatus(value);
            setPage(1);
          }}
        />
        <Button
          type="primary"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          新建分组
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
      <Table<GroupSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无分组' }}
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
      <GroupFormModal
        open={formOpen}
        record={editing}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </div>
  );
}
