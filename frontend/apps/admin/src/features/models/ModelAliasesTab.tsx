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
import dayjs from 'dayjs';
import { useState } from 'react';
import {
  createModelAlias,
  deleteModelAlias,
  listModelAliases,
  updateModelAlias,
  type ModelAliasStatus,
  type ModelAliasSummary
} from '../../api/models';
import { describeApiError, showApiError } from '../../app/feedback';
import {
  ModelAliasFormModal,
  type ModelAliasFormValues
} from './ModelAliasFormModal';
import { RouteTargetsDrawer } from './RouteTargetsDrawer';
import {
  PAGE_SIZE_OPTIONS,
  STATUS_LABELS,
  STATUS_OPTIONS
} from './constants';

export function ModelAliasesTab() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [searchText, setSearchText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [status, setStatus] = useState<ModelAliasStatus | undefined>(undefined);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ModelAliasSummary | null>(null);
  const [viewingTargets, setViewingTargets] =
    useState<ModelAliasSummary | null>(null);

  const listQuery = useQuery({
    queryKey: ['model-aliases', page, pageSize, keyword, status],
    queryFn: () => listModelAliases({ page, pageSize, keyword, status })
  });

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values
    }: {
      record: ModelAliasSummary | null;
      values: ModelAliasFormValues;
    }) => {
      const input = {
        name: values.name.trim(),
        provider_id: values.provider_id,
        description: (values.description ?? '').trim(),
        status: values.status
      };
      return record
        ? updateModelAlias(record.id, input)
        : createModelAlias(input);
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteModelAlias(id)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
  };

  const handleSubmit = async (values: ModelAliasFormValues) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values });
      notification.success({
        message: editing ? '模型别名已更新' : '模型别名已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新模型别名失败' : '创建模型别名失败'
      );
    }
  };

  const handleDelete = async (record: ModelAliasSummary) => {
    try {
      await deleteMutation.mutateAsync(record.id);
      notification.success({ message: '模型别名已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除模型别名失败');
    }
  };

  const columns: TableProps<ModelAliasSummary>['columns'] = [
    { title: '名称', dataIndex: 'name', key: 'name' },
    {
      title: '供应商',
      dataIndex: 'provider_name',
      key: 'provider_name',
      render: (value: string, record) => value || record.owned_by || '—'
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: ModelAliasStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    { title: '路由目标数', dataIndex: 'target_count', key: 'target_count' },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) => dayjs(value).format('YYYY-MM-DD HH:mm:ss')
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Space size="small">
          <Button
            type="link"
            size="small"
            onClick={() => setViewingTargets(record)}
          >
            路由目标
          </Button>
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
            title="确认删除该模型别名？"
            description="存在路由目标或价格时无法删除"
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
    ? describeApiError(listQuery.error, '加载模型别名列表失败')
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
          placeholder="搜索模型别名或供应商"
          aria-label="搜索模型别名"
          enterButton="搜索"
        />
        <Select
          allowClear
          value={status}
          placeholder="状态"
          aria-label="筛选模型别名状态"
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
          新建模型别名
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
      <Table<ModelAliasSummary>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无模型别名' }}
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
      <ModelAliasFormModal
        open={formOpen}
        record={editing}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
      <RouteTargetsDrawer
        alias={viewingTargets}
        onClose={() => setViewingTargets(null)}
      />
    </div>
  );
}
