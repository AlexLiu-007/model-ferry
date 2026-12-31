import {
  Button,
  Card,
  Popconfirm,
  Space,
  Tag,
  Tooltip,
  Typography
} from 'antd';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import type { ModelAliasSummary } from '../../api/models';
import {
  DEFAULT_ENTRY_PROTOCOLS,
  ENTRY_PROTOCOL_LABELS,
  MODALITY_LABELS,
  STATUS_LABELS,
  formatMultiplier,
  formatTokenCount,
  normalizeEntryProtocols,
  normalizeReasoningEfforts
} from './constants';

const LISTING_TOOLTIP = '配置模型路由后自动上架，租户可见';

const AVATAR_COLORS = [
  '#2563eb',
  '#1d4ed8',
  '#0ea5e9',
  '#3b82f6',
  '#0284c7'
];

function providerName(record: ModelAliasSummary): string {
  return record.provider_name || record.owned_by || '—';
}

function avatarInitial(name: string): string {
  const first = Array.from(name.trim())[0];
  return first ? first.toUpperCase() : '?';
}

function avatarColor(name: string): string {
  let hash = 0;
  for (const char of name) {
    hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  }
  return AVATAR_COLORS[hash % AVATAR_COLORS.length];
}

function CapabilitySummary({ record }: { record: ModelAliasSummary }) {
  const inputModalities = record.input_modalities ?? ['text'];
  const outputModalities = record.output_modalities ?? ['text'];
  const hasContext =
    record.max_context_tokens !== null &&
    record.max_context_tokens !== undefined;
  const hasOutput =
    record.max_output_tokens !== null &&
    record.max_output_tokens !== undefined;
  const thinkingEnabled = record.thinking_enabled ?? true;
  const reasoningEfforts = normalizeReasoningEfforts(record.reasoning_efforts);
  const entryProtocols = normalizeEntryProtocols(
    record.entry_protocols ?? DEFAULT_ENTRY_PROTOCOLS
  );
  return (
    <div className="model-capability">
      <div className="model-capability__row">
        <span className="model-capability__label">模态</span>
        <div className="model-capability__value">
          {inputModalities.map((modality) => (
            <Tag
              key={`in-${modality}`}
              className="model-capability__tag model-capability__tag--io"
            >
              {MODALITY_LABELS[modality] ?? modality}
            </Tag>
          ))}
          <span aria-hidden="true" className="model-capability__arrow">
            →
          </span>
          {outputModalities.map((modality) => (
            <Tag
              key={`out-${modality}`}
              className="model-capability__tag model-capability__tag--io"
            >
              {MODALITY_LABELS[modality] ?? modality}
            </Tag>
          ))}
        </div>
      </div>
      <div className="model-capability__row">
        <span className="model-capability__label">能力</span>
        <div className="model-capability__value">
          {record.supports_tools && (
            <Tag className="model-capability__tag model-capability__tag--feature">
              工具
            </Tag>
          )}
          {record.supports_structured_output && (
            <Tag className="model-capability__tag model-capability__tag--feature">
              结构化输出
            </Tag>
          )}
          <Tag
            className={`model-capability__tag ${
              thinkingEnabled
                ? 'model-capability__tag--on'
                : 'model-capability__tag--off'
            }`}
          >
            {thinkingEnabled ? '思考：开' : '思考：关'}
          </Tag>
          {thinkingEnabled && reasoningEfforts.length > 0 && (
            <span
              className="model-capability__note"
              title={`档位：${reasoningEfforts.join(' · ')}`}
            >
              {`档位：${reasoningEfforts.join(' · ')}`}
            </span>
          )}
        </div>
      </div>
      <div className="model-capability__row">
        <span className="model-capability__label">协议</span>
        <div className="model-capability__value model-capability__protocols">
          {entryProtocols.length > 0 ? (
            entryProtocols.map((protocol) => (
              <span key={protocol} className="model-capability__protocol">
                {ENTRY_PROTOCOL_LABELS[protocol] ?? protocol}
              </span>
            ))
          ) : (
            <span className="model-capability__protocol-empty">—</span>
          )}
        </div>
      </div>
      <div className="model-capability__row">
        <span className="model-capability__label">限额</span>
        <div className="model-capability__value">
          <span className="model-capability__meta">
            {hasContext || hasOutput
              ? `上下文 ${formatTokenCount(record.max_context_tokens)} · 输出 ${formatTokenCount(record.max_output_tokens)}`
              : '上下文/输出未限制'}
          </span>
        </div>
      </div>
    </div>
  );
}

export interface ModelAliasCardProps {
  record: ModelAliasSummary;
  canManageModel: boolean;
  canManagePrice: boolean;
  canReadDiscount: boolean;
  canManageDiscount: boolean;
  onVersions: (record: ModelAliasSummary) => void;
  onPricing: (record: ModelAliasSummary) => void;
  onDiscount: (record: ModelAliasSummary) => void;
  onEdit: (record: ModelAliasSummary) => void;
  onDelete: (record: ModelAliasSummary) => void;
}

function formatDiscountBadge(discountBp: number | undefined): string {
  const discount = discountBp ?? 10000;
  return discount === 10000 ? '无折扣' : `折扣 ${formatMultiplier(discount)}`;
}

export function ModelAliasCard({
  record,
  canManageModel,
  canManagePrice,
  canReadDiscount,
  canManageDiscount,
  onVersions,
  onPricing,
  onDiscount,
  onEdit,
  onDelete
}: ModelAliasCardProps) {
  const provider = providerName(record);
  const discount = record.discount_bp ?? 10000;
  const discountLabel = formatDiscountBadge(discount);
  const actions = [];
  if (canManageModel) {
    actions.push(
      <Button
        key="versions"
        type="link"
        size="small"
        onClick={() => onVersions(record)}
      >
        版本管理
      </Button>
    );
  }
  if (canManagePrice) {
    actions.push(
      <Button
        key="pricing"
        type="link"
        size="small"
        onClick={() => onPricing(record)}
      >
        价格配置
      </Button>
    );
  }
  if (canManageModel) {
    actions.push(
      <Button
        key="edit"
        type="link"
        size="small"
        onClick={() => onEdit(record)}
      >
        编辑
      </Button>
    );
  }
  const deleteAction = canManageModel ? (
    <Popconfirm
      title="确认删除该模型别名？"
      description="存在模型路由或价格时无法删除"
      okText="删除"
      cancelText="取消"
      okButtonProps={{ danger: true }}
      onConfirm={() => onDelete(record)}
    >
      <Button type="link" size="small" danger>
        删除
      </Button>
    </Popconfirm>
  ) : null;

  return (
    <Card className="model-alias-card">
      <div className="model-alias-card__body">
        <div className="model-alias-card__header">
          <div
            className="model-alias-avatar"
            style={{ backgroundColor: avatarColor(provider) }}
            aria-hidden="true"
          >
            {avatarInitial(provider)}
          </div>
          <div className="model-alias-card__heading">
            <Typography.Title
              level={4}
              className="model-alias-card__title"
              title={record.name}
            >
              {record.name}
            </Typography.Title>
            <span className="model-alias-card__provider" title={provider}>
              {provider}
            </span>
          </div>
          {canReadDiscount &&
            (canManageDiscount ? (
              <Tooltip title="点击设置模型默认折扣">
                <button
                  type="button"
                  className={`model-alias-card__discount-badge${
                    discount !== 10000
                      ? ' model-alias-card__discount-badge--active'
                      : ''
                  }`}
                  aria-label={`设置模型折扣 ${record.name}`}
                  onClick={() => onDiscount(record)}
                >
                  {discountLabel}
                </button>
              </Tooltip>
            ) : (
              <span
                className={`model-alias-card__discount-badge${
                  discount !== 10000
                    ? ' model-alias-card__discount-badge--active'
                    : ''
                }`}
                title="模型默认折扣"
              >
                {discountLabel}
              </span>
            ))}
        </div>
        <div className="model-alias-card__status-row">
          <Tag color={record.status === 'active' ? 'green' : 'default'}>
            {STATUS_LABELS[record.status]}
          </Tag>
          <Tooltip title={LISTING_TOOLTIP}>
            {record.is_listed ? <Tag color="green">已上架</Tag> : <Tag>未上架</Tag>}
          </Tooltip>
        </div>
        <Typography.Paragraph
          className="model-alias-card__description"
          title={record.description || undefined}
        >
          {record.description || '暂无描述'}
        </Typography.Paragraph>
        <div className="model-alias-card__capabilities">
          <CapabilitySummary record={record} />
        </div>
        <div className="model-alias-card__meta">
          <span className="model-alias-card__meta-item">
            <span className="model-alias-card__meta-label">当前版本</span>
            <span className="model-alias-card__meta-value">
              {record.active_version ? record.active_version : '未设置'}
            </span>
          </span>
          <span className="model-alias-card__meta-item">
            <span className="model-alias-card__meta-label">路由</span>
            <span className="model-alias-card__meta-value">
              {record.target_count}
            </span>
          </span>
          <span className="model-alias-card__meta-item">
            <span className="model-alias-card__meta-label">更新</span>
            <span className="model-alias-card__meta-value">
              {formatDateTimeShanghai(record.updated_at, '—').slice(0, 16)}
            </span>
          </span>
        </div>
        <div className="model-alias-card__actions">
          {actions.length > 0 || deleteAction ? (
            <>
              {actions.length > 0 && (
                <Space size={2} wrap className="model-alias-actions">
                  {actions}
                </Space>
              )}
              {deleteAction && (
                <div className="model-alias-card__danger-action">
                  {deleteAction}
                </div>
              )}
            </>
          ) : (
            <span className="model-alias-card__actions-empty">—</span>
          )}
        </div>
      </div>
    </Card>
  );
}
