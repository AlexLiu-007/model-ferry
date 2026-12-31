import {
  DownloadOutlined,
  SafetyCertificateOutlined,
  UploadOutlined
} from '@ant-design/icons';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Col,
  Descriptions,
  Drawer,
  Form,
  Input,
  Result,
  Row,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  Upload,
  type TableProps,
  type UploadFile,
  type UploadProps
} from 'antd';
import { useState } from 'react';
import { CopyButton, PageContainer } from '@model-ferry/shared-ui';
import {
  formatDateTimeShanghai,
  formatMoney
} from '@model-ferry/shared-utils';
import {
  createRechargeOrder,
  downloadAttachment,
  getRechargeOrder,
  listRechargeOrders,
  type RechargeAttachmentInput,
  type RechargeOrderSummary,
  type RechargeStatus
} from '../api/recharge';
import { describeApiError, showApiError } from '../app/feedback';
import { getPublicConfigRequest } from '../api/auth';
import { useAuth } from '../auth/useAuth';
import { parseYuanToMicroCny } from '../utils/money';

const { Text } = Typography;

const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];
const MAX_ORDER_AMOUNT = 1_000_000_000_000_000;
const MAX_ATTACHMENTS = 3;
const MAX_ATTACHMENT_BYTES = 2 * 1024 * 1024;
const ALLOWED_MIME = ['image/png', 'image/jpeg', 'image/webp', 'application/pdf'];

const STATUS_META: Record<RechargeStatus, { label: string; color: string }> = {
  pending: { label: '待审核', color: 'processing' },
  approved: { label: '已通过', color: 'success' },
  rejected: { label: '已驳回', color: 'error' }
};

const STATUS_OPTIONS = (
  Object.keys(STATUS_META) as RechargeStatus[]
).map((value) => ({ label: STATUS_META[value].label, value }));

const formatTime = (value: string | null | undefined): string =>
  formatDateTimeShanghai(value, '--');

interface RechargeFormValues {
  amountText: string;
  transferRef: string;
  remark?: string;
}

const readAsBase64 = (file: File): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = typeof reader.result === 'string' ? reader.result : '';
      const comma = result.indexOf(',');
      resolve(comma >= 0 ? result.slice(comma + 1) : result);
    };
    reader.onerror = () => reject(new Error('读取凭证失败'));
    reader.readAsDataURL(file);
  });

export function RechargePage() {
  const { user } = useAuth();

  if (!user) {
    return null;
  }

  if (user.role !== 'owner') {
    return (
      <Result
        status="403"
        title="无权限"
        subTitle="仅租户管理员可访问充值页面"
      />
    );
  }

  return <RechargeContent />;
}

function RechargeContent() {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [form] = Form.useForm<RechargeFormValues>();
  const [fileList, setFileList] = useState<UploadFile[]>([]);

  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [status, setStatus] = useState<RechargeStatus | undefined>(undefined);
  const [detailId, setDetailId] = useState<string | null>(null);

  const listQuery = useQuery({
    queryKey: ['portal-recharge-orders', page, pageSize, status],
    queryFn: () => listRechargeOrders({ page, page_size: pageSize, status })
  });

  const detailQuery = useQuery({
    queryKey: ['portal-recharge-order', detailId],
    queryFn: () => getRechargeOrder(detailId ?? ''),
    enabled: detailId !== null
  });

  const publicConfigQuery = useQuery({
    queryKey: ['portal-public-config'],
    queryFn: () => getPublicConfigRequest()
  });

  const createMutation = useMutation({
    mutationFn: (input: {
      amount: number;
      transfer_ref: string;
      remark?: string;
      attachments: RechargeAttachmentInput[];
    }) => createRechargeOrder(input)
  });

  const beforeUpload: UploadProps['beforeUpload'] = (file) => {
    if (!ALLOWED_MIME.includes(file.type)) {
      notification.error({
        message: '仅支持 PNG、JPEG、WEBP 或 PDF 格式的凭证'
      });
      return Upload.LIST_IGNORE;
    }
    if (file.size > MAX_ATTACHMENT_BYTES) {
      notification.error({ message: '单个凭证大小不能超过 2 MiB' });
      return Upload.LIST_IGNORE;
    }
    return false;
  };

  const handleFileListChange: UploadProps['onChange'] = ({ fileList: nextList }) => {
    if (nextList.length > MAX_ATTACHMENTS) {
      notification.error({ message: '最多上传 3 个凭证' });
      setFileList(nextList.slice(0, MAX_ATTACHMENTS));
      return;
    }
    setFileList(nextList);
  };

  const validateAmount = (_: unknown, value: string | undefined) => {
    const micro = parseYuanToMicroCny(value ?? '');
    if (micro === null || micro <= 0) {
      return Promise.reject(new Error('请输入大于 0 的金额，最多两位小数'));
    }
    if (micro > MAX_ORDER_AMOUNT) {
      return Promise.reject(new Error('金额超出上限'));
    }
    return Promise.resolve();
  };

  const handleSubmit = async (values: RechargeFormValues) => {
    const micro = parseYuanToMicroCny(values.amountText);
    if (micro === null || micro <= 0) {
      return;
    }
    try {
      const attachments = await Promise.all(
        fileList.map(async (item) => {
          const raw = item.originFileObj ?? (item as unknown as File);
          const contentBase64 = await readAsBase64(raw);
          return {
            file_name: item.name,
            content_type: item.type ?? '',
            content_base64: contentBase64
          };
        })
      );
      const remark = values.remark?.trim();
      await createMutation.mutateAsync({
        amount: micro,
        transfer_ref: values.transferRef.trim(),
        ...(remark ? { remark } : {}),
        attachments
      });
      notification.success({
        message: '充值申请已提交',
        description: `申请金额 ${formatMoney(micro, 'CNY')}，请等待审核。`
      });
      form.resetFields();
      setFileList([]);
      setPage(1);
      await queryClient.invalidateQueries({
        queryKey: ['portal-recharge-orders']
      });
    } catch (error) {
      showApiError(notification, error, '提交充值申请失败');
    }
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

  const columns: TableProps<RechargeOrderSummary>['columns'] = [
    {
      title: '金额（元）',
      dataIndex: 'amount',
      key: 'amount',
      render: (value: number) => formatMoney(value, 'CNY')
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
      title: '提交人',
      dataIndex: 'submitted_by_name',
      key: 'submitted_by_name'
    },
    {
      title: '提交时间',
      dataIndex: 'created_at',
      key: 'created_at',
      render: (value: string) => formatTime(value)
    },
    {
      title: '审核时间',
      dataIndex: 'reviewed_at',
      key: 'reviewed_at',
      render: (value: string | null) => formatTime(value)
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
  const publicConfig = publicConfigQuery.data;
  const rechargeInfoItems = publicConfig
    ? [
        { key: 'name', label: '户名', value: publicConfig.recharge_account_name },
        { key: 'bank', label: '开户行', value: publicConfig.recharge_bank_name },
        {
          key: 'number',
          label: '账号',
          value: publicConfig.recharge_account_number
        },
        {
          key: 'instructions',
          label: '充值说明',
          value: publicConfig.recharge_instructions
        }
      ].filter((item) => Boolean(item.value?.trim()))
    : [];

  return (
    <PageContainer
      title="充值"
      subtitle="提交对公转账凭证申请充值，审核通过后自动记入钱包余额"
    >
      <Row gutter={[20, 20]} className="recharge-layout" align="stretch">
        <Col xs={24} xl={15}>
          <Card title="申请充值" className="portal-card recharge-form-card">
            <p className="portal-section-hint">
              完成对公转账后填写到账信息并上传凭证，审核通过后将自动计入账户余额。
            </p>
            <Form<RechargeFormValues>
              form={form}
              layout="vertical"
              requiredMark={false}
              onFinish={handleSubmit}
            >
              <Row gutter={16}>
                <Col xs={24} md={12}>
                  <Form.Item
                    label="金额（元）"
                    name="amountText"
                    rules={[{ required: true, validator: validateAmount }]}
                    extra="最多两位小数，最小单位 0.01 元"
                  >
                    <Input
                      size="large"
                      placeholder="例如 1000.00"
                      aria-label="充值金额"
                      autoComplete="off"
                    />
                  </Form.Item>
                </Col>
                <Col xs={24} md={12}>
                  <Form.Item
                    label="转账流水号"
                    name="transferRef"
                    rules={[
                      { required: true, message: '请输入转账流水号' },
                      { max: 128, message: '转账流水号不能超过 128 个字符' }
                    ]}
                  >
                    <Input
                      size="large"
                      maxLength={128}
                      placeholder="银行转账流水号"
                      aria-label="转账流水号"
                      autoComplete="off"
                    />
                  </Form.Item>
                </Col>
              </Row>
              <Form.Item
                label="备注"
                name="remark"
                rules={[{ max: 500, message: '备注不能超过 500 个字符' }]}
              >
                <Input.TextArea
                  maxLength={500}
                  rows={3}
                  placeholder="选填，例如汇款银行或到账时间"
                  aria-label="备注"
                />
              </Form.Item>
              <Form.Item
                label="转账凭证"
                extra="最多 3 个，单个不超过 2 MiB，支持 PNG / JPEG / WEBP / PDF"
              >
                <Upload
                  multiple
                  accept={ALLOWED_MIME.join(',')}
                  fileList={fileList}
                  beforeUpload={beforeUpload}
                  onChange={handleFileListChange}
                  onRemove={(file) => {
                    setFileList((current) =>
                      current.filter((item) => item.uid !== file.uid)
                    );
                    return false;
                  }}
                >
                  <Button icon={<UploadOutlined aria-hidden="true" />}>
                    选择凭证文件
                  </Button>
                </Upload>
              </Form.Item>
              <div className="recharge-form-actions">
                <Button
                  type="primary"
                  size="large"
                  htmlType="submit"
                  loading={createMutation.isPending}
                >
                  提交申请
                </Button>
              </div>
            </Form>
          </Card>
        </Col>
        <Col xs={24} xl={9}>
          <Card
            title="充值说明"
            className="portal-card recharge-guide-card"
            extra={<SafetyCertificateOutlined aria-hidden="true" />}
          >
            <ol className="recharge-guide-list">
              <li>
                <strong>对公转账</strong>
                <span>向平台指定收款账户完成转账，并保留银行回单。</span>
              </li>
              <li>
                <strong>提交凭证</strong>
                <span>填写到账金额与流水号，上传清晰凭证以便快速审核。</span>
              </li>
              <li>
                <strong>审核入账</strong>
                <span>审核通过后余额自动更新，可立即用于模型调用。</span>
              </li>
            </ol>
            <Alert
              type="info"
              showIcon
              message="提示"
              description="请确保金额、流水号与银行回单一致；审核结果与备注可在右侧订单详情中查看。"
            />
            {publicConfigQuery.isLoading ? (
              <Text type="secondary">正在加载收款信息…</Text>
            ) : rechargeInfoItems.length > 0 ? (
              <Descriptions
                column={1}
                bordered
                size="small"
                title="收款账户信息"
                className="recharge-guide-account"
              >
                {rechargeInfoItems.map((item) => (
                  <Descriptions.Item key={item.key} label={item.label}>
                    <Space size={8} align="start">
                      <span>{item.value}</span>
                      <CopyButton value={item.value ?? ''} />
                    </Space>
                  </Descriptions.Item>
                ))}
              </Descriptions>
            ) : (
              <Text type="secondary">
                暂未配置收款账户信息，请联系平台运营获取。
              </Text>
            )}
          </Card>
        </Col>
      </Row>
      <Card title="我的充值订单" className="portal-card">
        <div className="portal-scope-note">
          <SafetyCertificateOutlined aria-hidden="true" />
          <Text type="secondary">
            仅租户管理员可提交并查看本租户全部充值订单；成员账号无法访问充值页面。
          </Text>
        </div>
        <div className="portal-filter-bar" role="search" aria-label="充值订单筛选">
          <div className="portal-filter-field portal-filter-field--compact">
            <span className="portal-filter-label">订单状态</span>
            <Select
              allowClear
              value={status}
              placeholder="全部状态"
              aria-label="筛选订单状态"
              options={STATUS_OPTIONS}
              style={{ width: 160 }}
              onChange={(value) => {
                setStatus(value);
                setPage(1);
              }}
            />
          </div>
          <span className="portal-filter-count">
            共 {listQuery.data?.total ?? 0} 条订单
          </span>
        </div>
        {listError && (
          <Alert
            className="portal-error"
            type="error"
            showIcon
            message={listError.message}
            description={listError.description}
          />
        )}
        <Table<RechargeOrderSummary>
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
      </Card>
      <Drawer
        open={detailId !== null}
        width={640}
        title="充值订单详情"
        onClose={() => setDetailId(null)}
        destroyOnHidden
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
              <Descriptions.Item label="金额（元）">
                {formatMoney(detail.order.amount, 'CNY')}
              </Descriptions.Item>
              <Descriptions.Item label="流水号">
                {detail.order.transfer_ref}
              </Descriptions.Item>
              <Descriptions.Item label="状态">
                <Tag color={STATUS_META[detail.order.status]?.color}>
                  {STATUS_META[detail.order.status]?.label ??
                    detail.order.status}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="提交人">
                {detail.order.submitted_by_name}
              </Descriptions.Item>
              <Descriptions.Item label="提交时间">
                {formatTime(detail.order.created_at)}
              </Descriptions.Item>
              <Descriptions.Item label="审核时间">
                {formatTime(detail.order.reviewed_at)}
              </Descriptions.Item>
              <Descriptions.Item label="用户备注">
                {detail.order.remark || '--'}
              </Descriptions.Item>
              <Descriptions.Item label="审核备注">
                {detail.order.review_remark || '--'}
              </Descriptions.Item>
            </Descriptions>
            <Card size="small" title="转账凭证">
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
            </Card>
          </Space>
        )}
      </Drawer>
    </PageContainer>
  );
}
