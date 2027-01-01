import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  Checkbox,
  Drawer,
  Form,
  Input,
  InputNumber,
  Select,
  Space,
  Spin,
  Tag,
  Tooltip,
  Typography
} from 'antd';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { ChannelSummary } from '../../api/channels';
import { listModelVersions } from '../../api/modelVersions';
import type { EntryProtocol, ModelAliasSummary } from '../../api/models';
import type { RouteTargetSummary } from '../../api/route-targets';
import { formHelp } from '../../components/formHelp';
import {
  DEFAULT_PROTOCOL,
  PROTOCOL_OPTIONS,
  protocolLabel
} from '../../utils/protocols';
import { DEFAULT_ENTRY_PROTOCOLS, MODEL_NAME_PATTERN } from './constants';

export interface RouteTargetFormRecord {
  id: string;
  alias_id: string;
  alias_name?: string;
  version_id?: string;
  version?: string;
  is_active_version?: boolean;
  channel_id: string;
  upstream_model: string;
  priority: number;
  weight: number;
  is_canary?: boolean;
  protocols: string[];
  normalize_targets?: Record<string, string>;
}

export interface RouteTargetChannelRow {
  existing_id?: string;
  channel_id?: string;
  upstream_model: string;
  priority: number;
  weight: number;
  is_canary: boolean;
  protocols: string[];
  normalize_targets: Record<string, string>;
}

export interface RouteTargetFormValues {
  alias_id: string;
  version_id?: string;
  channels: RouteTargetChannelRow[];
}

interface DraftChannelRow {
  key: string;
  existing_id?: string;
  channel_id?: string;
  upstream_model: string;
  priority: number | null;
  weight: number | null;
  is_canary: boolean;
  protocols: string[];
  normalize_targets: Record<string, string>;
}

interface RowErrors {
  channel?: string;
  upstream_model?: string;
  protocols?: string;
  priority?: string;
  weight?: string;
}

interface RouteTargetFormDrawerProps {
  open: boolean;
  record: RouteTargetFormRecord | null;
  aliases: ModelAliasSummary[];
  defaultAliasId?: string;
  channels: ChannelSummary[];
  editTargets?: RouteTargetSummary[];
  editLoading?: boolean;
  editError?: string | null;
  onRetryEdit?: () => void;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: RouteTargetFormValues) => Promise<void>;
}

const ENTRY_PROTOCOL_LABEL_MAP: Record<EntryProtocol, string> = {
  gemini_generate_content: 'Gemini generateContent',
  openai_chat: 'OpenAI Chat',
  openai_responses: 'OpenAI Responses',
  anthropic_messages: 'Anthropic Messages'
};

function entryProtocolLabel(code: string): string {
  return (
    ENTRY_PROTOCOL_LABEL_MAP[code as EntryProtocol] ?? protocolLabel(code)
  );
}

function channelOptionLabel(channel: ChannelSummary): string {
  const baseHost = channelBaseHost(channel.base_url);
  return baseHost ? `${channel.name}（${baseHost}）` : channel.name;
}

function channelBaseHost(baseUrl: string): string {
  if (!baseUrl) {
    return '';
  }
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

function fieldLabel(base: string, index: number): string {
  return index === 0 ? base : `${base} ${index + 1}`;
}

export const normalizeTargetsForRow = (
  protocols: readonly string[],
  entryProtocols: readonly string[],
  normalizeTargets?: Record<string, string>
): Record<string, string> => {
  if (protocols.length === 0) {
    return {};
  }
  const fallback = protocols[0];
  const normalized: Record<string, string> = {};
  for (const entryProtocol of entryProtocols) {
    if (protocols.includes(entryProtocol)) {
      continue;
    }
    const selected = normalizeTargets?.[entryProtocol];
    normalized[entryProtocol] =
      selected && protocols.includes(selected) ? selected : fallback;
  }
  return normalized;
};

function pruneNormalizeTargets(
  normalizeTargets: Record<string, string>,
  protocols: readonly string[]
): Record<string, string> {
  const next: Record<string, string> = {};
  for (const [entryProtocol, targetProtocol] of Object.entries(
    normalizeTargets
  )) {
    if (protocols.includes(targetProtocol)) {
      next[entryProtocol] = targetProtocol;
    }
  }
  return next;
}

function createDraftRow(
  key: string,
  upstreamModel: string,
  overrides: Partial<DraftChannelRow> = {}
): DraftChannelRow {
  return {
    key,
    channel_id: undefined,
    upstream_model: upstreamModel,
    priority: 100,
    weight: 1,
    is_canary: false,
    protocols: [DEFAULT_PROTOCOL],
    normalize_targets: {},
    ...overrides
  };
}

export function RouteTargetFormDrawer({
  open,
  record,
  aliases,
  defaultAliasId,
  channels,
  editTargets,
  editLoading = false,
  editError = null,
  onRetryEdit,
  submitting,
  onCancel,
  onSubmit
}: RouteTargetFormDrawerProps) {
  const isEdit = record !== null;
  const rowKeyRef = useRef(0);
  const loadedEditKeyRef = useRef<string | null>(null);
  const [aliasId, setAliasId] = useState<string | undefined>(undefined);
  const [versionId, setVersionId] = useState<string | undefined>(undefined);
  const [rows, setRows] = useState<DraftChannelRow[]>([]);
  const [rowErrors, setRowErrors] = useState<Record<number, RowErrors>>({});
  const [formErrors, setFormErrors] = useState<string[]>([]);

  const nextRowKey = () => {
    rowKeyRef.current += 1;
    return `row-${rowKeyRef.current}`;
  };

  const versionsQuery = useQuery({
    queryKey: ['model-versions', aliasId ?? ''],
    queryFn: () => listModelVersions(aliasId as string),
    enabled: open && !isEdit && Boolean(aliasId)
  });
  const aliasVersions = versionsQuery.data?.items;
  const versionOptions = (aliasVersions ?? []).map((version) => ({
    label: `${version.version}（${version.status === 'active' ? '生效' : '停用'}）`,
    value: version.id
  }));
  const selectedAliasHasNoVersions =
    !isEdit &&
    Boolean(aliasId) &&
    versionsQuery.isSuccess &&
    (aliasVersions?.length ?? 0) === 0;

  const selectedAlias = useMemo(
    () => aliases.find((alias) => alias.id === aliasId),
    [aliases, aliasId]
  );
  const entryProtocols = useMemo<readonly string[]>(() => {
    const protocols = selectedAlias?.entry_protocols;
    return protocols && protocols.length > 0
      ? protocols
      : DEFAULT_ENTRY_PROTOCOLS;
  }, [selectedAlias]);

  useEffect(() => {
    if (!open) {
      loadedEditKeyRef.current = null;
      return;
    }
    setRowErrors({});
    setFormErrors([]);
    if (record) {
      loadedEditKeyRef.current = null;
      setAliasId(record.alias_id);
      setVersionId(record.version_id);
      setRows([]);
      return;
    }
    const defaultAlias = aliases.find((alias) => alias.id === defaultAliasId);
    setAliasId(defaultAliasId);
    setVersionId(undefined);
    setRows([
      createDraftRow(
        nextRowKey(),
        defaultAlias?.name ?? ''
      )
    ]);
    // Initialize only when opening or switching record.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, record?.id, defaultAliasId]);

  useEffect(() => {
    if (!open || isEdit || !aliasId) {
      return;
    }
    const aliasName = aliases.find((alias) => alias.id === aliasId)?.name;
    if (!aliasName) {
      return;
    }
    setRows((currentRows) =>
      currentRows.some((row) => !row.upstream_model)
        ? currentRows.map((row) =>
            !row.upstream_model
              ? { ...row, upstream_model: aliasName }
              : row
          )
        : currentRows
    );
  }, [aliases, aliasId, isEdit, open]);

  useEffect(() => {
    if (!open || isEdit || !aliasVersions || aliasVersions.length === 0) {
      return;
    }
    const activeVersion =
      aliasVersions.find((version) => version.status === 'active') ??
      aliasVersions[0];
    setVersionId((current) =>
      current && aliasVersions.some((version) => version.id === current)
        ? current
        : activeVersion.id
    );
  }, [aliasVersions, isEdit, open]);

  useEffect(() => {
    if (!open || !record || !editTargets) {
      return;
    }
    const editKey = `${record.alias_id}:${record.version_id ?? ''}:${editTargets
      .map((target) => target.id)
      .join(',')}`;
    if (loadedEditKeyRef.current === editKey) {
      return;
    }
    loadedEditKeyRef.current = editKey;
    setRows(
      editTargets.map((target) =>
        createDraftRow(target.id, target.upstream_model, {
          existing_id: target.id,
          channel_id: target.channel_id,
          priority: target.priority,
          weight: target.weight,
          is_canary: target.is_canary === true,
          protocols: [...target.protocols],
          normalize_targets: { ...(target.normalize_targets ?? {}) }
        })
      )
    );
  }, [editTargets, open, record]);

  const aliasOptions: { label: string; value: string }[] = aliases.map(
    (alias) => ({
      label: alias.owned_by ? `${alias.name}（${alias.owned_by}）` : alias.name,
      value: alias.id
    })
  );
  if (
    record &&
    !aliasOptions.some((option) => option.value === record.alias_id)
  ) {
    const existing = aliases.find((alias) => alias.id === record.alias_id);
    if (existing) {
      aliasOptions.unshift({
        label: existing.owned_by
          ? `${existing.name}（${existing.owned_by}）`
          : existing.name,
        value: existing.id
      });
    } else if (record.alias_name) {
      aliasOptions.unshift({
        label: record.alias_name,
        value: record.alias_id
      });
    }
  }

  const channelOptions = useMemo(() => {
    const knownChannelIds = new Set<string>();
    for (const target of editTargets ?? []) {
      knownChannelIds.add(target.channel_id);
    }
    for (const row of rows) {
      if (row.channel_id) {
        knownChannelIds.add(row.channel_id);
      }
    }
    return channels
      .filter(
        (channel) =>
          channel.status === 'active' || knownChannelIds.has(channel.id)
      )
      .map((channel) => {
        const label = channelOptionLabel(channel);
        return {
          label,
          value: channel.id,
          title: label
        };
      });
  }, [channels, editTargets, rows]);

  const editLocked = isEdit && !editTargets;
  const showEditLoading = editLocked && editLoading;
  const activeDialogRecordName =
    selectedAlias?.name ??
    (record?.alias_id === aliasId ? record?.alias_name : undefined);

  const updateRow = (
    index: number,
    updater: (row: DraftChannelRow) => DraftChannelRow
  ) => {
    setRows((currentRows) =>
      currentRows.map((row, rowIndex) =>
        rowIndex === index ? updater(row) : row
      )
    );
    setRowErrors((current) => {
      if (!current[index]) {
        return current;
      }
      const next = { ...current };
      delete next[index];
      return next;
    });
    setFormErrors([]);
  };

  const handleAliasChange = (nextAliasId?: string) => {
    const previousAlias = aliases.find((alias) => alias.id === aliasId);
    const nextAlias = aliases.find((alias) => alias.id === nextAliasId);
    setAliasId(nextAliasId);
    setVersionId(undefined);
    setRows((currentRows) =>
      currentRows.map((row) =>
        !row.upstream_model ||
        (previousAlias && row.upstream_model === previousAlias.name)
          ? { ...row, upstream_model: nextAlias?.name ?? '' }
          : row
      )
    );
    setRowErrors({});
    setFormErrors([]);
  };

  const handleAddRow = () => {
    if (editLocked) {
      return;
    }
    const lastRow = rows[rows.length - 1];
    const nextPriority =
      lastRow && typeof lastRow.priority === 'number'
        ? lastRow.priority + 1
        : 100;
    setRows((currentRows) => [
      ...currentRows,
      createDraftRow(
        nextRowKey(),
        selectedAlias?.name ?? '',
        { priority: nextPriority }
      )
    ]);
    setFormErrors([]);
  };

  const handleRemoveRow = (index: number) => {
    setRows((currentRows) =>
      currentRows.length <= 1
        ? currentRows
        : currentRows.filter((_, rowIndex) => rowIndex !== index)
    );
    setRowErrors({});
    setFormErrors([]);
  };

  const validate = (): RouteTargetChannelRow[] | null => {
    const nextRowErrors: Record<number, RowErrors> = {};
    const nextFormErrors: string[] = [];
    if (!aliasId) {
      nextFormErrors.push('请选择模型别名');
    }
    if (!isEdit && !versionId) {
      nextFormErrors.push(
        selectedAliasHasNoVersions
          ? '该模型暂无版本，请先在版本管理中创建版本'
          : '请选择版本'
      );
    }
    if (rows.length === 0) {
      nextFormErrors.push('请至少配置一个渠道');
    }
    const seen = new Set<string>();
    let duplicate = false;
    rows.forEach((row, index) => {
      const errors: RowErrors = {};
      if (!row.channel_id) {
        errors.channel = '请选择渠道';
      }
      const upstream = row.upstream_model.trim();
      if (!upstream) {
        errors.upstream_model = '请输入上游模型名';
      } else if (row.upstream_model.length > 128) {
        errors.upstream_model = '上游模型名不能超过 128 个字符';
      } else if (!MODEL_NAME_PATTERN.test(row.upstream_model)) {
        errors.upstream_model =
          '上游模型名仅支持字母、数字与 . _ : / - 字符';
      }
      if (row.protocols.length === 0) {
        errors.protocols = '请至少选择一个上游协议';
      }
      if (
        row.priority === null ||
        row.priority === undefined ||
        Number.isNaN(row.priority)
      ) {
        errors.priority = '请输入优先级';
      } else if (row.priority < 0 || row.priority > 1000) {
        errors.priority = '优先级需在 0 到 1000 之间';
      }
      if (
        row.weight === null ||
        row.weight === undefined ||
        Number.isNaN(row.weight)
      ) {
        errors.weight = '请输入权重';
      } else if (row.weight < 0 || row.weight > 1000) {
        errors.weight = '权重需在 0 到 1000 之间';
      }
      if (row.channel_id && upstream) {
        const duplicateKey = `${row.channel_id}::${upstream.toLowerCase()}`;
        if (seen.has(duplicateKey)) {
          duplicate = true;
        }
        seen.add(duplicateKey);
      }
      if (Object.keys(errors).length > 0) {
        nextRowErrors[index] = errors;
      }
    });
    if (duplicate) {
      nextFormErrors.push(
        '同一版本内不能重复配置相同的渠道与上游模型'
      );
    }
    setRowErrors(nextRowErrors);
    setFormErrors(nextFormErrors);
    if (
      nextFormErrors.length > 0 ||
      Object.keys(nextRowErrors).length > 0
    ) {
      return null;
    }
    return rows.map((row) => ({
      existing_id: row.existing_id,
      channel_id: row.channel_id,
      upstream_model: row.upstream_model.trim(),
      priority: row.priority as number,
      weight: row.weight as number,
      is_canary: row.is_canary,
      protocols: row.protocols,
      normalize_targets: normalizeTargetsForRow(
        row.protocols,
        entryProtocols,
        row.normalize_targets
      )
    }));
  };

  const handleSubmit = () => {
    if (editLocked) {
      return;
    }
    const validatedChannels = validate();
    if (!validatedChannels || !aliasId) {
      return;
    }
    void onSubmit({
      alias_id: aliasId,
      version_id: isEdit ? record?.version_id : versionId,
      channels: validatedChannels
    });
  };

  const renderRowPreview = (row: DraftChannelRow | undefined, index: number) => {
    const protocols = row?.protocols ?? [];
    if (protocols.length === 0) {
      return (
        <Typography.Text type="warning">请选择上游协议</Typography.Text>
      );
    }
    const firstProtocol = protocols[0];
    return (
      <Space size={[8, 8]} wrap>
        {entryProtocols.map((entryProtocol) => {
          const passthrough = protocols.includes(entryProtocol);
          const label = entryProtocolLabel(entryProtocol);
          if (passthrough) {
            return (
              <Space key={entryProtocol} size={4}>
                <Typography.Text>{label}</Typography.Text>
                <Tag color="green" aria-label={`${label} 透传`}>
                  透传
                </Tag>
              </Space>
            );
          }
          const selectedTarget = row?.normalize_targets[entryProtocol];
          const targetProtocol =
            selectedTarget && protocols.includes(selectedTarget)
              ? selectedTarget
              : firstProtocol;
          const targetOptions = protocols.map((protocol) => ({
            label: protocolLabel(protocol),
            value: protocol
          }));
          return (
            <Space key={entryProtocol} size={4}>
              <Typography.Text>{label}</Typography.Text>
              <Tooltip title="该渠道不支持此对外协议，将按所选上游协议归一化转换">
                <Tag color="orange" aria-label={`${label} 归一化`}>
                  归一化
                </Tag>
              </Tooltip>
              <Typography.Text type="secondary">→</Typography.Text>
              <Select
                size="small"
                style={{ minWidth: 140 }}
                aria-label={fieldLabel(`${label} 归一化目标协议`, index)}
                value={targetProtocol}
                options={targetOptions}
                onChange={(value: string) =>
                  updateRow(index, (current) => ({
                    ...current,
                    normalize_targets: {
                      ...current.normalize_targets,
                      [entryProtocol]: value
                    }
                  }))
                }
              />
            </Space>
          );
        })}
      </Space>
    );
  };

  return (
    <Drawer
      open={open}
      placement="right"
      width={800}
      title={isEdit ? '编辑模型路由' : '新建模型路由'}
      onClose={onCancel}
      destroyOnHidden
      footer={
        <Space style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <Button onClick={onCancel}>取消</Button>
          <Button
            type="primary"
            loading={submitting}
            disabled={selectedAliasHasNoVersions || editLocked}
            onClick={handleSubmit}
          >
            {isEdit ? '保存修改' : '创建'}
          </Button>
        </Space>
      }
    >
      <Form layout="vertical" requiredMark={false} component="div">
        <Form.Item label="模型别名" required>
          <Select
            showSearch
            optionFilterProp="label"
            disabled={isEdit}
            value={aliasId}
            options={aliasOptions}
            aria-label="模型别名"
            placeholder="选择模型别名"
            onChange={handleAliasChange}
          />
        </Form.Item>
        {isEdit ? (
          <Form.Item label="版本">
            <Input
              disabled
              aria-label="版本"
              value={record?.version ?? '—'}
            />
          </Form.Item>
        ) : (
          <>
            {selectedAliasHasNoVersions && (
              <Alert
                type="warning"
                showIcon
                style={{ marginBottom: 12 }}
                message="该模型暂无版本，请先在版本管理中创建版本"
              />
            )}
            <Form.Item
              label="版本"
              required
              validateStatus={
                formErrors.includes('请选择版本') ? 'error' : undefined
              }
              help={
                formErrors.includes('请选择版本')
                  ? '请选择版本'
                  : undefined
              }
            >
              <Select
                value={versionId}
                options={versionOptions}
                loading={versionsQuery.isLoading}
                disabled={!aliasId || selectedAliasHasNoVersions}
                aria-label="版本"
                placeholder={
                  selectedAliasHasNoVersions
                    ? '该模型暂无版本，请先在版本管理中创建版本'
                    : aliasId
                      ? '选择版本（默认生效版本）'
                      : '请先选择模型别名'
                }
                onChange={(value?: string) => {
                  setVersionId(value);
                  setFormErrors([]);
                }}
              />
            </Form.Item>
          </>
        )}
        {activeDialogRecordName && isEdit && (
          <Typography.Paragraph type="secondary" style={{ marginTop: -8 }}>
            正在配置模型「{activeDialogRecordName}」该版本下的全部渠道路由
          </Typography.Paragraph>
        )}
        {editError && (
          <Alert
            type="error"
            showIcon
            style={{ marginBottom: 12 }}
            message={editError}
            action={
              onRetryEdit ? (
                <Button
                  size="small"
                  loading={editLoading}
                  onClick={onRetryEdit}
                >
                  重试
                </Button>
              ) : undefined
            }
          />
        )}
        {formErrors.length > 0 && (
          <Alert
            type="error"
            showIcon
            style={{ marginBottom: 12 }}
            message={
              <Space direction="vertical" size={0}>
                {formErrors.map((message) => (
                  <Typography.Text key={message} type="danger">
                    {message}
                  </Typography.Text>
                ))}
              </Space>
            }
          />
        )}
        <Spin spinning={showEditLoading}>
          {rows.map((row, index) => {
            const errors = rowErrors[index] ?? {};
            return (
              <div
                key={row.key}
                data-testid={`route-target-channel-row-${index + 1}`}
                style={{
                  border: '1px solid #f0f0f0',
                  borderRadius: 8,
                  padding: 12,
                  marginBottom: 12
                }}
              >
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    marginBottom: 8
                  }}
                >
                  <Typography.Text strong>
                    渠道 {index + 1}
                    {row.existing_id ? '（已有）' : ''}
                  </Typography.Text>
                  <Button
                    type="link"
                    danger
                    size="small"
                    disabled={rows.length <= 1}
                    aria-label={fieldLabel('删除渠道', index)}
                    onClick={() => handleRemoveRow(index)}
                  >
                    删除
                  </Button>
                </div>
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: '1fr 1fr',
                    columnGap: 12
                  }}
                >
                  <Form.Item
                    label={fieldLabel('渠道', index)}
                    required
                    validateStatus={errors.channel ? 'error' : undefined}
                    help={errors.channel}
                    style={{ marginBottom: 12 }}
                  >
                    <Select
                      showSearch
                      optionFilterProp="label"
                      value={row.channel_id}
                      options={channelOptions}
                      aria-label={fieldLabel('路由渠道', index)}
                      placeholder="选择渠道"
                      onChange={(value?: string) =>
                        updateRow(index, (current) => ({
                          ...current,
                          channel_id: value
                        }))
                      }
                    />
                  </Form.Item>
                  <Form.Item
                    label={fieldLabel('上游模型名', index)}
                    required
                    validateStatus={
                      errors.upstream_model ? 'error' : undefined
                    }
                    help={errors.upstream_model}
                    style={{ marginBottom: 12 }}
                  >
                    <Input
                      maxLength={128}
                      autoComplete="off"
                      value={row.upstream_model}
                      aria-label={fieldLabel('上游模型名', index)}
                      placeholder="如 gpt-4o-2024-08-06"
                      onChange={(event) =>
                        updateRow(index, (current) => ({
                          ...current,
                          upstream_model: event.target.value
                        }))
                      }
                    />
                  </Form.Item>
                  <Form.Item
                    label={fieldLabel('上游协议', index)}
                    required
                    tooltip={formHelp(
                      '可多选，保持选择顺序；默认 OpenAI Chat（openai_chat）',
                      360
                    )}
                    validateStatus={errors.protocols ? 'error' : undefined}
                    help={errors.protocols}
                    style={{ marginBottom: 12 }}
                  >
                    <Select
                      mode="multiple"
                      allowClear
                      showSearch
                      optionFilterProp="label"
                      value={row.protocols}
                      options={PROTOCOL_OPTIONS}
                      aria-label={fieldLabel('上游协议', index)}
                      placeholder="选择上游协议"
                      onChange={(value: string[] | undefined) =>
                        updateRow(index, (current) => {
                          const nextProtocols = value ?? [];
                          return {
                            ...current,
                            protocols: nextProtocols,
                            normalize_targets: pruneNormalizeTargets(
                              current.normalize_targets,
                              nextProtocols
                            )
                          };
                        })
                      }
                    />
                  </Form.Item>
                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns: '1fr 1fr',
                      columnGap: 12
                    }}
                  >
                    <Form.Item
                      label={fieldLabel('优先级', index)}
                      required
                      tooltip={formHelp(
                        '升序 = 高优先，数值越小越先尝试',
                        300
                      )}
                      validateStatus={errors.priority ? 'error' : undefined}
                      help={errors.priority}
                      style={{ marginBottom: 12 }}
                    >
                      <InputNumber
                        precision={0}
                        style={{ width: '100%' }}
                        value={row.priority}
                        aria-label={fieldLabel('路由优先级', index)}
                        placeholder="0-1000"
                        onChange={(value) =>
                          updateRow(index, (current) => ({
                            ...current,
                            priority:
                              typeof value === 'number' ? value : null
                          }))
                        }
                      />
                    </Form.Item>
                    <Form.Item
                      label={fieldLabel('权重', index)}
                      required
                      validateStatus={errors.weight ? 'error' : undefined}
                      help={errors.weight}
                      style={{ marginBottom: 12 }}
                    >
                      <InputNumber
                        precision={0}
                        style={{ width: '100%' }}
                        value={row.weight}
                        aria-label={fieldLabel('路由权重', index)}
                        placeholder="0-1000"
                        onChange={(value) =>
                          updateRow(index, (current) => ({
                            ...current,
                            weight: typeof value === 'number' ? value : null
                          }))
                        }
                      />
                    </Form.Item>
                  </div>
                  <Form.Item style={{ marginBottom: 8 }}>
                    <Checkbox
                      checked={row.is_canary}
                      onChange={(event) =>
                        updateRow(index, (current) => ({
                          ...current,
                          is_canary: event.target.checked
                        }))
                      }
                    >
                      灰度路由（同优先级按权重分流）
                    </Checkbox>
                  </Form.Item>
                </div>
                <div
                  aria-label={fieldLabel('协议变换预览', index)}
                  data-testid={`route-target-preview-${index + 1}`}
                >
                  <Typography.Text type="secondary" strong>
                    协议变换预览：
                  </Typography.Text>
                  <div style={{ marginTop: 4 }}>
                    {renderRowPreview(row, index)}
                  </div>
                </div>
              </div>
            );
          })}
          <Button
            type="dashed"
            block
            disabled={editLocked}
            onClick={handleAddRow}
          >
            添加渠道
          </Button>
        </Spin>
      </Form>
    </Drawer>
  );
}
