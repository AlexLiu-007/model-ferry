import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Drawer,
  Form,
  Input,
  Modal,
  Popconfirm,
  Select,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
  type TableProps
} from 'antd';
import { useEffect, useState } from 'react';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import type { BillingItemSummary } from '../../api/billingItems';
import { fetchAllUsageMappings } from '../../api/options';
import {
  deleteUsageMapping,
  getUsageMappingTemplates,
  updateUsageMapping,
  upsertUsageMapping,
  type UsageMappingStatus,
  type UsageMappingSummary
} from '../../api/usageMappings';
import { describeApiError, showApiError } from '../../app/feedback';
import { formHelp } from '../../components/formHelp';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import { usePermissions } from '../../auth/usePermissions';
import {
  STANDARD_MAPPING_PROTOCOL_OPTIONS,
  protocolLabel
} from '../../utils/protocols';
import { STATUS_LABELS, STATUS_OPTIONS } from '../models/constants';

interface BillingItemMappingDrawerProps {
  item: BillingItemSummary | null;
  onClose: () => void;
}

interface ProtocolRow {
  code: string;
  label: string;
}

interface MappingFormValues {
  protocol_code: string;
  configText: string;
  status: UsageMappingStatus;
}

// 官方标准协议无对应字段的预置计费项（Seedream/Wan 等厂商扩展），无映射行时视为不适用。
const UNMAPPABLE_PRESET_ITEM_CODES: Record<string, true> = {
  image_input_count: true,
  video_input_seconds: true,
  video_output_seconds: true
};

function formatConfigText(config: unknown): string {
  if (typeof config === 'string') {
    return config;
  }
  return JSON.stringify(config ?? {}, null, 2);
}

function parseMappingConfigText(
  text: string
): { ok: true; value: unknown } | { ok: false; message: string } {
  const trimmed = text.trim();
  if (!trimmed) {
    return { ok: false, message: '请输入映射配置' };
  }
  if (trimmed.startsWith('{') || trimmed.startsWith('"')) {
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (typeof parsed === 'string') {
        return parsed.trim()
          ? { ok: true, value: parsed.trim() }
          : { ok: false, message: '简写路径不能为空' };
      }
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        return { ok: true, value: parsed };
      }
      return { ok: false, message: '映射配置需为 JSON 对象或路径字符串' };
    } catch {
      return { ok: false, message: '映射配置 JSON 格式不正确' };
    }
  }
  if (!/^[A-Za-z_][A-Za-z0-9_.]*$/.test(trimmed)) {
    return {
      ok: false,
      message: '简写路径格式不正确（如 usage.generated_images）'
    };
  }
  return { ok: true, value: trimmed };
}

function summarizeConfig(config: unknown): string {
  const text =
    typeof config === 'string' ? config : JSON.stringify(config ?? {});
  return text.length > 100 ? `${text.slice(0, 97)}...` : text;
}

function ProtocolMappingFormModal({
  open,
  record,
  itemCode,
  protocols,
  submitting,
  onCancel,
  onSubmit
}: {
  open: boolean;
  record: UsageMappingSummary | null;
  itemCode: string;
  protocols: ProtocolRow[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: MappingFormValues, config: unknown) => Promise<void>;
}) {
  const [form] = Form.useForm<MappingFormValues>();
  const isEdit = record !== null;

  useEffect(() => {
    if (!open) {
      return;
    }
    form.setFieldsValue({
      protocol_code: record?.protocol_code ?? undefined,
      configText: record ? formatConfigText(record.config) : '',
      status: record?.status ?? 'active'
    });
  }, [form, open, record]);

  const protocolOptions = protocols.map((protocol) => ({
    label: `${protocol.label}（${protocol.code}）`,
    value: protocol.code
  }));

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑用量映射' : '新增用量映射'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      width={640}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-protocol-mapping'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          protocol_code: record?.protocol_code ?? undefined,
          configText: record ? formatConfigText(record.config) : '',
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          const parsed = parseMappingConfigText(values.configText);
          if (!parsed.ok) {
            return;
          }
          void onSubmit(values, parsed.value);
        }}
      >
        <Form.Item label="协议" name="protocol_code" rules={[{ required: true, message: '请选择协议' }]}>
          <Select
            showSearch
            optionFilterProp="label"
            disabled={isEdit}
            options={protocolOptions}
            aria-label="映射协议"
            placeholder="选择协议"
          />
        </Form.Item>
        <Form.Item label="计量项" extra={itemCode}>
          <Input disabled value={itemCode} aria-label="映射计量项编码" />
        </Form.Item>
        <Form.Item
          label="映射配置"
          name="configText"
          tooltip={formHelp(
            '支持简写路径（如 usage.prompt_tokens）或 JSON（如 {"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}）',
            460
          )}
          rules={[
            { required: true, message: '请输入映射配置' },
            {
              validator: (_, value: string | undefined) => {
                const parsed = parseMappingConfigText(value ?? '');
                return parsed.ok
                  ? Promise.resolve()
                  : Promise.reject(new Error(parsed.message));
              }
            }
          ]}
        >
          <Input.TextArea
            rows={8}
            aria-label="映射配置"
            placeholder='usage.prompt_tokens 或 {"sources":[{"paths":["usage.prompt_tokens"],"sign":1}]}'
          />
        </Form.Item>
        <Form.Item label="状态" name="status">
          <Select options={STATUS_OPTIONS} aria-label="映射状态" />
        </Form.Item>
      </Form>
    </Modal>
  );
}

export function BillingItemMappingDrawer({
  item,
  onClose
}: BillingItemMappingDrawerProps) {
  const { notification } = App.useApp();
  const { can } = usePermissions();
  const queryClient = useQueryClient();
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<UsageMappingSummary | null>(null);
  const canManage = can('usage_mapping:manage');
  const itemCode = item?.code ?? '';

  const templatesQuery = useQuery({
    queryKey: ['usage-mapping-templates'],
    queryFn: getUsageMappingTemplates,
    enabled: item !== null
  });

  const listQuery = useQuery({
    queryKey: ['usage-mappings', 'billing-item', itemCode],
    queryFn: () => fetchAllUsageMappings(itemCode),
    enabled: item !== null
  });

  const mappings = listQuery.data?.items ?? [];
  const protocolMappings = mappings.filter((mapping) => mapping.alias_id === null);
  const aliasMappings = mappings.filter((mapping) => mapping.alias_id !== null);

  const templateByCode = new Map(
    (templatesQuery.data?.protocols ?? []).map((template) => [
      template.protocol_code,
      template
    ])
  );
  const protocols: ProtocolRow[] = STANDARD_MAPPING_PROTOCOL_OPTIONS.map(
    (option) => {
      const template = templateByCode.get(option.value);
      return {
        code: option.value,
        label: template?.label ?? option.label
      };
    }
  );

  const presetItemCodes = new Set<string>(
    Object.keys(UNMAPPABLE_PRESET_ITEM_CODES)
  );
  for (const template of templateByCode.values()) {
    for (const templateItem of template.items) {
      presetItemCodes.add(templateItem.item_code);
    }
  }

  const isNotApplicable = (protocolCode: string): boolean => {
    const template = templateByCode.get(protocolCode);
    if (!template || !presetItemCodes.has(itemCode)) {
      return false;
    }
    return !template.items.some(
      (templateItem) => templateItem.item_code === itemCode
    );
  };

  const saveMutation = useMutation({
    mutationFn: ({
      record,
      values,
      config
    }: {
      record: UsageMappingSummary | null;
      values: MappingFormValues;
      config: unknown;
    }) => {
      if (record) {
        return updateUsageMapping(record.id, {
          config,
          status: values.status
        });
      }
      return upsertUsageMapping({
        protocol_code: values.protocol_code,
        item_code: itemCode,
        config,
        status: values.status
      });
    }
  });

  const deleteMutation = useMutation({
    mutationFn: (mappingId: string) => deleteUsageMapping(mappingId)
  });

  const invalidate = async () => {
    await queryClient.invalidateQueries({ queryKey: ['usage-mappings'] });
    await queryClient.invalidateQueries({
      queryKey: ['usage-mapping-templates']
    });
  };

  const handleSubmit = async (values: MappingFormValues, config: unknown) => {
    try {
      await saveMutation.mutateAsync({ record: editing, values, config });
      notification.success({
        message: editing ? '用量映射已更新' : '用量映射已创建'
      });
      setFormOpen(false);
      setEditing(null);
      await invalidate();
    } catch (error) {
      showApiError(
        notification,
        error,
        editing ? '更新用量映射失败' : '创建用量映射失败'
      );
    }
  };

  const handleDelete = async (mapping: UsageMappingSummary) => {
    try {
      await deleteMutation.mutateAsync(mapping.id);
      notification.success({ message: '用量映射已删除' });
      await invalidate();
    } catch (error) {
      showApiError(notification, error, '删除用量映射失败');
    }
  };

  const columns: TableProps<ProtocolRow>['columns'] = [
    {
      title: '协议',
      key: 'protocol',
      render: (_, record) => (
        <Space direction="vertical" size={0}>
          <span>{record.label}</span>
          <Typography.Text type="secondary">{record.code}</Typography.Text>
        </Space>
      )
    },
    {
      title: '状态',
      key: 'status',
      render: (_, record) => {
        const mapping = protocolMappings.find(
          (itemMapping) =>
            itemMapping.protocol_code === record.code &&
            itemMapping.alias_id === null
        );
        if (!mapping) {
          if (isNotApplicable(record.code)) {
            return (
              <Tooltip title="官方标准协议 usage 无对应字段，可按需新增自定义映射">
                <Tag>不适用</Tag>
              </Tooltip>
            );
          }
          return <Tag>未映射</Tag>;
        }
        return (
          <Tag color={mapping.status === 'active' ? 'green' : 'default'}>
            {STATUS_LABELS[mapping.status]}
          </Tag>
        );
      }
    },
    {
      title: '映射配置',
      key: 'config',
      render: (_, record) => {
        const mapping = protocolMappings.find(
          (itemMapping) =>
            itemMapping.protocol_code === record.code &&
            itemMapping.alias_id === null
        );
        if (!mapping) {
          return <Typography.Text type="secondary">—</Typography.Text>;
        }
        return (
          <span title={formatConfigText(mapping.config)}>
            {summarizeConfig(mapping.config)}
          </span>
        );
      }
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => {
        const mapping = protocolMappings.find(
          (itemMapping) =>
            itemMapping.protocol_code === record.code &&
            itemMapping.alias_id === null
        );
        if (!mapping) {
          return canManage ? (
            <Button
              type="link"
              size="small"
              onClick={() => {
                setEditing(null);
                setFormOpen(true);
              }}
            >
              新增映射
            </Button>
          ) : null;
        }
        if (!canManage) {
          return null;
        }
        return (
          <Space size="small">
            <Button
              type="link"
              size="small"
              onClick={() => {
                setEditing(mapping);
                setFormOpen(true);
              }}
            >
              编辑
            </Button>
            <Popconfirm
              title={`确认删除协议 ${protocolLabel(record.code)} 的用量映射？`}
              okText="删除"
              cancelText="取消"
              okButtonProps={{ danger: true }}
              onConfirm={() => handleDelete(mapping)}
            >
              <Button type="link" size="small" danger>
                删除
              </Button>
            </Popconfirm>
          </Space>
        );
      }
    }
  ];

  const overrideColumns: TableProps<UsageMappingSummary>['columns'] = [
    {
      title: '模型别名',
      key: 'alias',
      render: (_, record) => record.alias_name || record.alias_id || '—'
    },
    {
      title: '协议',
      dataIndex: 'protocol_code',
      key: 'protocol_code',
      render: (value: string | null) => (value ? protocolLabel(value) : '—')
    },
    {
      title: '映射配置',
      dataIndex: 'config',
      key: 'config',
      render: (value: unknown) => (
        <span title={formatConfigText(value)}>{summarizeConfig(value)}</span>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (value: UsageMappingStatus) => (
        <Tag color={value === 'active' ? 'green' : 'default'}>
          {STATUS_LABELS[value]}
        </Tag>
      )
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) => formatDateTimeShanghai(value, '--')
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载用量映射失败')
    : null;

  return (
    <>
      <Drawer
        open={item !== null}
        placement="right"
        width={820}
        title={
          item ? `用量映射 · ${item.name}(${item.code})` : '用量映射'
        }
        onClose={() => {
          setFormOpen(false);
          setEditing(null);
          onClose();
        }}
        destroyOnHidden
      >
        {!canManage && (
          <Alert
            type="info"
            showIcon
            message="当前账号只读：仅超级管理员可维护用量映射"
            style={{ marginBottom: 12 }}
          />
        )}
        <OptionsTruncatedHint
          truncated={listQuery.data?.truncated}
          message="用量映射数量超过 2000 条，仅加载前 2000 条"
        />
        {listError && (
          <Alert
            type="error"
            showIcon
            message={listError.message}
            description={listError.description}
            style={{ marginBottom: 12 }}
          />
        )}
        <Typography.Paragraph type="secondary">
          按协议维护该计量项从上游 usage/请求/响应中取值的路径；协议模板对同协议下全部模型生效，模型别名覆盖优先级更高。
        </Typography.Paragraph>
        <Table<ProtocolRow>
          rowKey="code"
          size="small"
          columns={columns}
          dataSource={protocols}
          loading={listQuery.isFetching || templatesQuery.isFetching}
          pagination={false}
          locale={{ emptyText: '暂无协议模板' }}
        />
        {aliasMappings.length > 0 && (
          <div style={{ marginTop: 20 }}>
            <Typography.Title level={5}>模型别名覆盖（只读）</Typography.Title>
            <Table<UsageMappingSummary>
              rowKey="id"
              size="small"
              columns={overrideColumns}
              dataSource={aliasMappings}
              pagination={false}
            />
          </div>
        )}
      </Drawer>
      <ProtocolMappingFormModal
        open={formOpen}
        record={editing}
        itemCode={itemCode}
        protocols={protocols}
        submitting={saveMutation.isPending}
        onCancel={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
