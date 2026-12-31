import { DownloadOutlined } from '@ant-design/icons';
import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient
} from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Descriptions,
  Drawer,
  Form,
  Input,
  Modal,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import { useMemo, useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  approveRechargeOrder,
  downloadAttachment,
  getRechargeOrder,
  listRechargeOrders,
  rejectRechargeOrder,
  type AdminRechargeOrder,
  type RechargeStatus
} from '../../api/recharge';
import { fetchAllTenants } from '../../api/options';
import { describeApiError, showApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import { tenantOptionLabel } from '../../utils/tenant';
import { PAGE_SIZE_OPTIONS } from '../wallets/constants';
import { formatMoney } from '../../utils/money';

const { Text } = Typography;

const STATUS_META: Record<RechargeStatus, { label: string; color: string }> = {
  pending: { label: '待审核', color: 'processing' },
  approved: { label: '已通过', color: 'success' },
  rejected: { label: '已驳回', color: 'error' }
};

const STATUS_OPTIONS = (
  Object.keys(STATUS_META) as RechargeStatus[]
).map((value) => ({ label: STATUS_META[value].label, value }));

const formatTime = (value: string | null | undefined): string =>
  value ? formatDateTimeShanghai(value, '--') : '--';

interface RejectFormValues {
  reviewRemark: string;
}

function RejectModal({
  order,
  onClose
}: {
  order: AdminRechargeOrder | null;
  onClose: () => void;
}) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<RejectFormValues>();

  const rejectMutation = useMutation({
    mutationFn: (values: RejectFormValues) =>
      rejectRechargeOrder(order?.id ?? '', values.reviewRemark)
  });

  const handleClose = () => {
    form.resetFields();
    onClose();
  };

  const handleSubmit = async (values: RejectFormValues) => {
    try {
      await rejectMutation.mutateAsync(values);
      notification.success({ message: '充值申请已驳回' });
      await queryClient.invalidateQueries({ queryKey: ['recharges'] });
      await queryClient.invalidateQueries({ queryKey: ['recharge-detail'] });
      handleClose();
    } catch (error) {
      showApiError(notification, error, '驳回充值申请失败');
    }
  };

  return (
    <Modal
      open={order !== null}
      title="驳回充值申请"
      okText="确认驳回"
      cancelText="取消"
      okButtonProps={{ danger: true }}
      confirmLoading={rejectMutation.isPending}
      onOk={() => form.submit()}
      onCancel={handleClose}
      destroyOnHidden
    >
      <Form<RejectFormValues>
        form={form}
        layout="vertical"
        requiredMark={false}
        preserve={false}
        onFinish={handleSubmit}
      >
        <Form.Item
          label="驳回备注"
          name="reviewRemark"
          rules={[
            {
              required: true,
              whitespace: true,
              message: '请填写驳回备注'
            },
            { max: 500, message: '驳回备注不能超过 500 个字符' }
          ]}
        >
          <Input.TextArea
            maxLength={500}
            rows={3}
            placeholder="请说明驳回原因，例如未查询到对应转账"
            aria-label="驳回备注"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}

export function RechargesPage() {
  const { notification, modal } = App.useApp();
  const queryClient = useQueryClient();
  const { can } = usePermissions();
  const canReview = can('recharge:review');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [status, setStatus] = useState<RechargeStatus | undefined>(undefined);
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [keywordText, setKeywordText] = useState('');
  const [keyword, setKeyword] = useState('');
  const [detailId, setDetailId] = useState<string | null>(null);
  const [rejectTarget, setRejectTarget] =
    useState<AdminRechargeOrder | null>(null);

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'options'],
    queryFn: fetchAllTenants
  });

  const tenantOptions = useMemo(
    () =>
      (tenantsQuery.data?.items ?? []).map((tenant) => ({
        label: tenantOptionLabel(tenant),
        value: tenant.id
      })),
    [tenantsQuery.data]
  );

  const listQuery = useQuery({
    queryKey: ['recharges', page, pageSize, status, tenantId, keyword],
    queryFn: () =>
      listRechargeOrders({
        page,
        page_size: pageSize,
        status,
        tenant_id: tenantId,
        keyword
      }),
    placeholderData: keepPreviousData
  });

  const detailQuery = useQuery({
    queryKey: ['recharge-detail', detailId],
    queryFn: () => getRechargeOrder(detailId ?? ''),
    enabled: detailId !== null
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => approveRechargeOrder(id)
  });

  const handleApprove = (order: AdminRechargeOrder) => {
    modal.confirm({
      title: '确认通过该充值申请？',
      content: `租户「${order.tenant_name}」充值 ${formatMoney(order.amount, order.currency || 'CNY')}，流水号 ${order.transfer_ref}。通过后将立即记入钱包余额。`,
      okText: '确认通过',
      cancelText: '取消',
      onOk: async () => {
        try {
          await approveMutation.mutateAsync(order.id);
          notification.success({ message: '充值申请已通过' });
          await queryClient.invalidateQueries({ queryKey: ['recharges'] });
          await queryClient.invalidateQueries({ queryKey: ['recharge-detail'] });
          await queryClient.invalidateQueries({ queryKey: ['wallets'] });
          setDetailId(null);
        } catch (error) {
          showApiError(notification, error, '审核通过失败');
        }
      }
    });
  };

  const handleDownload = async (
    orderId: string,
    attachmentId: string,
    fileName: string
  ) => {
    try {
      await downloadAttachment(orderId, attachmentId, fileName);
    } catch (error) {
      showApiError(notification, error, '下载凭证失败');
    }
  };

  const handleRejectSuccess = () => {
    setRejectTarget(null);
    setDetailId(null);
  };

  const columns: TableProps<AdminRechargeOrder>['columns'] = [
    { title: '租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    {
      title: '提交人',
      dataIndex: 'submitted_by_email',
      key: 'submitted_by_email'
    },
    {
      title: '金额（元）',
      dataIndex: 'amount',
      key: 'amount',
      render: (value: number, record: AdminRechargeOrder) =>
        formatMoney(value, record.currency || 'CNY')
    },
    { title: '流水号', dataIndex: 'transfer_ref', key: 'transfer_ref' },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: RechargeStatus) => {
        const meta = STATUS_META[value];
        return <Tag color={meta?.color}>{meta?.label ?? value}</Tag>;
      }
    },
    {
      title: '提交时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) => formatTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Button
          type="link"
          size="small"
          onClick={() => setDetailId(record.id)}
        >
          查看详情
        </Button>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载充值订单失败')
    : null;
  const detailError = detailQuery.isError
    ? describeApiError(detailQuery.error, '加载订单详情失败')
    : null;
  const detail = detailQuery.data;

  return (
    <PageContainer
      title="充值审核"
      subtitle="审核租户提交的充值申请，通过后按订单金额入账"
    >
      <div className="admin-users-toolbar">
        <Select
          allowClear
          value={status}
          placeholder="订单状态"
          aria-label="按状态筛选充值订单"
          options={STATUS_OPTIONS}
          style={{ width: 140 }}
          onChange={(value) => {
            setStatus(value);
            setKeyword(keywordText.trim());
            setPage(1);
          }}
        />
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={tenantId}
          placeholder="所属租户"
          aria-label="按租户筛选充值订单"
          options={tenantOptions}
          style={{ width: 220 }}
          onChange={(value) => {
            setTenantId(value);
            setPage(1);
          }}
        />
        <Input.Search
          allowClear
          value={keywordText}
          onChange={(event) => setKeywordText(event.target.value)}
          onSearch={(value) => {
            setKeyword(value.trim());
            setPage(1);
          }}
          placeholder="搜索流水号 / 租户 / 提交人邮箱"
          aria-label="搜索充值订单"
          enterButton="搜索"
          style={{ width: 320 }}
        />
      </div>
      <OptionsTruncatedHint truncated={tenantsQuery.data?.truncated} />
      {listError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<AdminRechargeOrder>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无充值订单' }}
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
      <Drawer
        open={detailId !== null}
        width={680}
        title="充值订单详情"
        onClose={() => setDetailId(null)}
        destroyOnHidden
        extra={
          canReview && detail?.order.status === 'pending' ? (
            <Space>
              <Button
                type="primary"
                loading={approveMutation.isPending}
                onClick={() => handleApprove(detail.order)}
              >
                通过
              </Button>
              <Button danger onClick={() => setRejectTarget(detail.order)}>
                驳回
              </Button>
            </Space>
          ) : null
        }
      >
        {detailError && (
          <Alert
            type="error"
            showIcon
            message={detailError.message}
            description={detailError.description}
            style={{ marginBottom: 16 }}
          />
        )}
        {detail && (
          <Space direction="vertical" size="large" style={{ width: '100%' }}>
            <Descriptions column={1} bordered size="small">
              <Descriptions.Item label="订单号">
                {detail.order.id}
              </Descriptions.Item>
              <Descriptions.Item label="租户">
                {detail.order.tenant_name}
              </Descriptions.Item>
              <Descriptions.Item label="提交人">
                {detail.order.submitted_by_email}
              </Descriptions.Item>
              <Descriptions.Item label="金额（元）">
                {formatMoney(
                  detail.order.amount,
                  detail.order.currency || 'CNY'
                )}
              </Descriptions.Item>
              <Descriptions.Item label="流水号">
                {detail.order.transfer_ref}
              </Descriptions.Item>
              <Descriptions.Item label="申请备注">
                {detail.order.remark || '--'}
              </Descriptions.Item>
              <Descriptions.Item label="状态">
                <Tag color={STATUS_META[detail.order.status]?.color}>
                  {STATUS_META[detail.order.status]?.label ??
                    detail.order.status}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="提交时间">
                {formatTime(detail.order.created_at)}
              </Descriptions.Item>
              <Descriptions.Item label="审核时间">
                {formatTime(detail.order.reviewed_at)}
              </Descriptions.Item>
              <Descriptions.Item label="审核备注">
                {detail.order.review_remark || '--'}
              </Descriptions.Item>
            </Descriptions>
            <div>
              <Text strong>转账凭证</Text>
              <div style={{ marginTop: 8 }}>
                {detail.attachments.length === 0 ? (
                  <Text type="secondary">未上传凭证</Text>
                ) : (
                  <Space direction="vertical" style={{ width: '100%' }}>
                    {detail.attachments.map((item) => (
                      <Space key={item.id} size="small">
                        <Text>{item.file_name}</Text>
                        <Text type="secondary">
                          {item.content_type} · {item.size_bytes} 字节
                        </Text>
                        <Button
                          type="link"
                          size="small"
                          icon={<DownloadOutlined aria-hidden="true" />}
                          onClick={() =>
                            void handleDownload(
                              detail.order.id,
                              item.id,
                              item.file_name
                            )
                          }
                        >
                          下载
                        </Button>
                      </Space>
                    ))}
                  </Space>
                )}
              </div>
            </div>
          </Space>
        )}
      </Drawer>
      <RejectModal
        order={rejectTarget}
        onClose={() => {
          handleRejectSuccess();
        }}
      />
    </PageContainer>
  );
}
