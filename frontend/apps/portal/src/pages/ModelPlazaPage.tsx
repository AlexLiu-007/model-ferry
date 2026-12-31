import {
  ApiOutlined,
  CopyOutlined,
  SearchOutlined
} from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Col,
  Descriptions,
  Drawer,
  Empty,
  Input,
  Row,
  Select,
  Space,
  Spin,
  Tag,
  Typography
} from 'antd';
import { useEffect, useRef, useState } from 'react';
import { fetchAllPages } from '@model-ferry/shared-http';
import { PageContainer, copyText } from '@model-ferry/shared-ui';
import { formatMoneyExact } from '@model-ferry/shared-utils';
import { getKeySecret, listKeys, type KeySummary } from '../api/keys';
import {
  listPortalModels,
  type PortalModel,
  type PortalModelModality,
  type PortalModelPricing,
  type PortalPricingItem,
  type PortalPricingSchedule,
  type ReasoningEffort
} from '../api/models';
import { describeApiError } from '../app/feedback';

const MODALITY_LABELS: Record<PortalModelModality, string> = {
  text: '文本',
  image: '图片',
  audio: '音频',
  video: '视频'
};

const REASONING_EFFORT_ORDER: ReasoningEffort[] = [
  'low',
  'medium',
  'high',
  'xhigh',
  'max'
];

const PROTOCOL_LABELS: Record<string, string> = {
  openai_chat: 'OpenAI Chat',
  openai_responses: 'OpenAI Responses',
  openai_realtime: 'OpenAI Realtime',
  openai_images: 'OpenAI Images',
  openai_audio: 'OpenAI Audio',
  anthropic_messages: 'Anthropic Messages',
  gemini_generate_content: 'Gemini generateContent',
  bedrock_converse: 'AWS Bedrock Converse',
  deepseek_chat: 'DeepSeek Chat',
  moonshot_chat: 'Kimi Chat',
  moonshot_messages: 'Kimi Messages',
  dashscope_chat: 'Qwen DashScope',
  ark_chat: '火山方舟 Chat',
  ark_images: 'Seedream 图片',
  ark_video: '视频',
  zhipu_chat: '智谱 GLM',
  minimax_chat: 'MiniMax Chat',
  minimax_messages: 'MiniMax Messages',
  openrouter_chat: 'OpenRouter',
  xai_chat: 'xAI Grok'
};

const DEFAULT_PROTOCOL_PRIORITY = [
  'openai_responses',
  'openai_chat',
  'anthropic_messages'
];

const AVATAR_COLORS = [
  '#2563eb',
  '#1d4ed8',
  '#0ea5e9',
  '#3b82f6',
  '#0284c7'
];

const PRICING_UNIT_LABELS: Record<string, string> = {
  token: 'tokens',
  image: '张',
  second: '秒',
  request: '次',
  page: '页',
  character: '字符',
  custom: '次'
};

const FALLBACK_GATEWAY_PUBLIC_BASE_URL = 'https://api.example.com';
const PLACEHOLDER_API_KEY = '$API_KEY';

function configuredGatewayPublicBaseUrl(): string {
  const raw = import.meta.env.VITE_GATEWAY_PUBLIC_BASE_URL;
  if (typeof raw !== 'string') {
    return '';
  }
  return raw.trim().replace(/\/+$/, '');
}

function resolveGatewayPublicBaseUrl(): string {
  return configuredGatewayPublicBaseUrl() || FALLBACK_GATEWAY_PUBLIC_BASE_URL;
}

function exampleHint(baseUrl: string): string {
  const configured = configuredGatewayPublicBaseUrl().length > 0;
  const addressHint = configured
    ? `示例中的 ${baseUrl} 为当前网关地址；`
    : `示例中的 ${baseUrl} 为占位网关地址，请配置 VITE_GATEWAY_PUBLIC_BASE_URL 或替换为实际网关地址；`;
  return (
    addressHint +
    `选择 API Key 后复制示例将自动替换 ${PLACEHOLDER_API_KEY} 为完整 Key，完整 Key 仅保存在当前页面内存、不落盘。`
  );
}
const NO_KEY_COPY_WARNING = '请先选择 API Key，已复制占位示例';
const SECRET_UNAVAILABLE_COPY_WARNING =
  '该 API Key 需重新创建后才能自动填充完整 Key，已复制占位示例';

type CurlCopyMode = 'key' | 'no-key' | 'unavailable';

const APPLIES_TO_LABELS: Record<string, string> = {
  both: '售价与成本',
  sale: '仅售价',
  cost: '仅成本'
};

const DAY_LABELS: Record<string, string> = {
  '*': '每天',
  'mon-fri': '周一至周五',
  'sat-sun': '周六至周日',
  mon: '周一',
  tue: '周二',
  wed: '周三',
  thu: '周四',
  fri: '周五',
  sat: '周六',
  sun: '周日'
};

interface ProviderFilter {
  provider_id: string;
  name: string;
}

const CONTEXT_FILTERS: ReadonlyArray<{
  value: number | null;
  label: string;
}> = [
  { value: null, label: '全部' },
  { value: 128000, label: '≥128K' },
  { value: 256000, label: '≥256K' },
  { value: 1000000, label: '≥1M' }
];

type CapabilityFilter = 'tools' | 'structured_output' | 'thinking';

const CAPABILITY_FILTERS: ReadonlyArray<{
  value: CapabilityFilter;
  label: string;
}> = [
  { value: 'tools', label: '支持工具' },
  { value: 'structured_output', label: '支持结构化输出' },
  { value: 'thinking', label: '支持思考' }
];

type ModelSortMode =
  | 'default'
  | 'context_desc'
  | 'input_price_asc'
  | 'output_price_asc';

const SORT_OPTIONS: ReadonlyArray<{ value: ModelSortMode; label: string }> = [
  { value: 'default', label: '默认排序' },
  { value: 'context_desc', label: '上下文从大到小' },
  { value: 'input_price_asc', label: '输入价格从低到高（原币）' },
  { value: 'output_price_asc', label: '输出价格从低到高（原币）' }
];

const modelSupportsCapability = (
  model: PortalModel,
  capability: CapabilityFilter
): boolean => {
  if (capability === 'tools') {
    return model.supports_tools === true;
  }
  if (capability === 'structured_output') {
    return model.supports_structured_output === true;
  }
  return model.thinking_enabled === true;
};

const modelPriceValue = (
  model: PortalModel,
  field: 'input_per_million_micro' | 'output_per_million_micro'
): number | null => {
  const value = model.pricing?.[field];
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
};

function protocolLabel(code: string): string {
  return PROTOCOL_LABELS[code] ?? code;
}

function buildProviderOptions(models: readonly PortalModel[]): ProviderFilter[] {
  const byId = new Map<string, string>();
  for (const model of models) {
    if (!model.provider_id || byId.has(model.provider_id)) {
      continue;
    }
    byId.set(model.provider_id, supplierName(model));
  }
  return Array.from(byId, ([provider_id, name]) => ({ provider_id, name })).sort(
    (left, right) =>
      left.name.localeCompare(right.name, 'zh-CN') ||
      left.provider_id.localeCompare(right.provider_id)
  );
}

function supplierName(model: PortalModel): string {
  return model.provider_name || model.owned_by || '—';
}

function avatarInitial(name: string): string {
  const trimmed = name.trim();
  const first = Array.from(trimmed)[0];
  return first ? first.toUpperCase() : '?';
}

function avatarColor(name: string): string {
  let hash = 0;
  for (const char of name) {
    hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  }
  return AVATAR_COLORS[hash % AVATAR_COLORS.length];
}

function formatReasoningEfforts(
  efforts: readonly ReasoningEffort[] | undefined
): string {
  const selected = new Set(efforts ?? []);
  const ordered = REASONING_EFFORT_ORDER.filter((effort) =>
    selected.has(effort)
  );
  return ordered.length > 0 ? ordered.join(' · ') : '—';
}

function formatTokenCount(value: number | null | undefined): string {
  if (value === null || value === undefined) {
    return '—';
  }
  if (value >= 1_000_000) {
    return `${Number((value / 1_000_000).toFixed(2))}M`;
  }
  if (value >= 1_000) {
    return `${Number((value / 1_000).toFixed(1))}k`;
  }
  return String(value);
}

function hasCardPricing(
  pricing: PortalModelPricing | null | undefined
): pricing is PortalModelPricing {
  return (
    pricing !== null &&
    pricing !== undefined &&
    (pricing.input_per_million_micro !== null ||
      pricing.output_per_million_micro !== null)
  );
}

function formatCardPriceLine(
  label: string,
  micro: number | null,
  pricing: PortalModelPricing
): string {
  if (micro === null) {
    return `${label}：待配置`;
  }
  return `${label}：${formatMoneyExact(micro, pricing.currency)} / M Tokens`;
}

function formatScheduleDayToken(token: string): string {
  const trimmed = token.trim();
  return DAY_LABELS[trimmed.toLowerCase()] ?? trimmed;
}

function formatScheduleDays(value: unknown): string | null {
  if (Array.isArray(value)) {
    const parts = value
      .map((item) => formatScheduleDayToken(String(item)))
      .filter((item) => item.length > 0);
    return parts.length > 0 ? parts.join('、') : null;
  }
  if (typeof value !== 'string' || value.trim().length === 0) {
    return null;
  }
  const tokens = value
    .split(',')
    .map((item) => formatScheduleDayToken(item))
    .filter((item) => item.length > 0);
  return tokens.length > 0 ? tokens.join('、') : null;
}

function formatScheduleTimes(value: unknown): string | null {
  if (Array.isArray(value)) {
    const parts = value
      .map((item) => String(item).trim())
      .filter((item) => item.length > 0);
    return parts.length > 0 ? parts.join('、') : null;
  }
  if (typeof value !== 'string' || value.trim().length === 0) {
    return null;
  }
  return value.trim();
}

function formatMultiplierBp(value: unknown): string {
  const bp =
    typeof value === 'number' && Number.isFinite(value) ? value : 10000;
  return String(Number((bp / 10000).toFixed(2)));
}

function formatScheduleHoliday(value: unknown): string | null {
  if (typeof value !== 'string') {
    return null;
  }
  const mode = value.trim().toLowerCase();
  if (mode === 'only') {
    return '仅节假日';
  }
  if (mode === 'exclude') {
    return '非节假日';
  }
  return null;
}

function formatScheduleRules(rules: unknown): string[] {
  const list = Array.isArray(rules) ? rules : [];
  const lines: string[] = [];
  let hasUnconditional = false;
  for (const raw of list) {
    if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) {
      continue;
    }
    const rule = raw as Record<string, unknown>;
    const when =
      rule.when !== null &&
      typeof rule.when === 'object' &&
      !Array.isArray(rule.when)
        ? (rule.when as Record<string, unknown>)
        : {};
    const days = formatScheduleDays(when.days);
    const times = formatScheduleTimes(when.time);
    const holiday = formatScheduleHoliday(when.holiday);
    const unconditional = days === null && times === null && holiday === null;
    if (unconditional) {
      hasUnconditional = true;
    }
    const baseLabel = unconditional
      ? '其他时段'
      : [days, times].filter((part): part is string => part !== null).join(' ');
    const whenLabel =
      holiday === null
        ? baseLabel
        : baseLabel.length > 0
          ? `${baseLabel}（${holiday}）`
          : holiday;
    const multiplier = formatMultiplierBp(rule.multiplier_bp);
    const appliesTo =
      typeof rule.applies_to === 'string' && rule.applies_to.length > 0
        ? (APPLIES_TO_LABELS[rule.applies_to] ?? rule.applies_to)
        : null;
    const suffix = appliesTo ? `（${appliesTo}）` : '';
    lines.push(`${whenLabel}：${multiplier} 倍${suffix}`);
  }
  if (!hasUnconditional) {
    lines.push('其他时段：1 倍（基础价）');
  }
  return lines;
}

function formatPricingUnit(item: PortalPricingItem): string {
  if (item.unit === 'token') {
    return `/ ${formatTokenCount(item.per_units)} tokens`;
  }
  const unitLabel = PRICING_UNIT_LABELS[item.unit] ?? item.unit;
  return item.per_units === 1
    ? `/ ${unitLabel}`
    : `/ ${item.per_units} ${unitLabel}`;
}

function priceForLevel(
  item: PortalPricingItem,
  levelKey: string,
  defaultLevel: string
): number | undefined {
  const direct = item.prices[levelKey];
  if (direct !== undefined) {
    return direct;
  }
  if (levelKey === defaultLevel) {
    return item.prices.default;
  }
  return undefined;
}

function pickDefaultProtocol(protocols: readonly string[]): string {
  for (const preferred of DEFAULT_PROTOCOL_PRIORITY) {
    if (protocols.includes(preferred)) {
      return preferred;
    }
  }
  return protocols[0] ?? '';
}

function buildCurlExample(
  protocol: string,
  modelName: string,
  baseUrl: string
): string | null {
  const model = JSON.stringify(modelName);
  const curl = (args: {
    path: string;
    headers: string[];
    body: string;
  }): string => {
    const lines = [
      `curl -X POST ${baseUrl}${args.path} \\`,
      ...args.headers.map((header) => `  -H "${header}" \\`),
      '  -H "Content-Type: application/json" \\',
      `  -d '${args.body.replace(/'/g, `'\\''`)}'`
    ];
    return lines.join('\n');
  };

  if (protocol === 'openai_chat') {
    return curl({
      path: '/v1/chat/completions',
      headers: [`Authorization: Bearer ${PLACEHOLDER_API_KEY}`],
      body: `{"model":${model},"messages":[{"role":"user","content":"Hello"}]}`
    });
  }
  if (protocol === 'openai_responses') {
    return curl({
      path: '/v1/responses',
      headers: [`Authorization: Bearer ${PLACEHOLDER_API_KEY}`],
      body: `{"model":${model},"input":"Hello"}`
    });
  }
  if (protocol === 'anthropic_messages') {
    return curl({
      path: '/v1/messages',
      headers: [
        `x-api-key: ${PLACEHOLDER_API_KEY}`,
        'anthropic-version: 2023-06-01'
      ],
      body:
        `{"model":${model},"max_tokens":1024,` +
        '"messages":[{"role":"user","content":"Hello"}]}'
    });
  }
  if (protocol === 'gemini_generate_content') {
    return curl({
      path: `/v1beta/models/${encodeURIComponent(modelName)}:generateContent`,
      headers: [`x-goog-api-key: ${PLACEHOLDER_API_KEY}`],
      body: '{"contents":[{"parts":[{"text":"Hello"}]}]}'
    });
  }
  return null;
}

function ModalityTagList({
  modalities,
  soft = false
}: {
  modalities: PortalModelModality[] | undefined;
  soft?: boolean;
}) {
  const values: PortalModelModality[] =
    modalities && modalities.length > 0 ? modalities : ['text'];
  return (
    <span className="model-plaza-modality-list">
      {values.map((modality) => (
        <Tag key={modality} color="blue" bordered={!soft}>
          {MODALITY_LABELS[modality] ?? modality}
        </Tag>
      ))}
    </span>
  );
}

function ModelNameCopyButton({
  modelName,
  onCopy
}: {
  modelName: string;
  onCopy: (modelName: string) => void;
}) {
  return (
    <Button
      type="text"
      size="small"
      className="model-plaza-copy-btn"
      icon={<CopyOutlined aria-hidden="true" />}
      aria-label={`复制模型名称 ${modelName}`}
      title="复制模型名称"
      onClick={(event) => {
        event.stopPropagation();
        onCopy(modelName);
      }}
    />
  );
}

function ModelPricingScheduleSection({
  schedule
}: {
  schedule: PortalPricingSchedule;
}) {
  const lines = formatScheduleRules(schedule.rules);
  return (
    <div className="model-plaza-schedule">
      <Typography.Title level={5} className="model-drawer__section-title">
        分时规则
      </Typography.Title>
      <div className="model-plaza-schedule__meta">
        <Typography.Text strong>{schedule.name}</Typography.Text>
        {schedule.description && (
          <Typography.Text type="secondary" className="model-plaza-schedule__description">
            {schedule.description}
          </Typography.Text>
        )}
        <Typography.Text type="secondary">
          {`时区：${schedule.timezone || '—'}`}
        </Typography.Text>
      </div>
      {lines.length > 0 && (
        <ul className="model-plaza-schedule__rules">
          {lines.map((line, index) => (
            <li key={`${index}-${line}`}>{line}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

function ModelPricingSection({
  pricing
}: {
  pricing: PortalModelPricing | null | undefined;
}) {
  const levels =
    pricing && pricing.levels.length > 0
      ? pricing.levels
      : [
          {
            key: pricing?.default_level || 'default',
            when: {}
          }
        ];
  return (
    <div>
      <Typography.Title level={5} className="model-drawer__section-title">
        价格明细
      </Typography.Title>
      {!pricing || pricing.items.length === 0 ? (
        <Typography.Text type="secondary">暂无价格配置</Typography.Text>
      ) : (
        <>
          <Typography.Text
            type="secondary"
            className="model-plaza-price__currency"
          >
            {`币种：${pricing.currency}`}
          </Typography.Text>
          <div className="model-plaza-price-table-wrap">
            <table className="model-plaza-price-table">
              <thead>
                <tr>
                  <th>计费项</th>
                  <th>单位</th>
                  {levels.map((level) => (
                    <th
                      key={level.key}
                      title={
                        Object.keys(level.when ?? {}).length > 0
                          ? JSON.stringify(level.when)
                          : undefined
                      }
                    >
                      <span className="model-plaza-price-table__level">
                        {level.key}
                        {level.key === pricing.default_level && (
                          <Tag
                            color="blue"
                            bordered={false}
                            className="model-plaza-price-table__default"
                          >
                            默认
                          </Tag>
                        )}
                      </span>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {pricing.items.map((item) => (
                  <tr key={item.item_code}>
                    <td>
                      <div className="model-plaza-price-item__name">
                        {item.name}
                      </div>
                      <code className="model-plaza-price-item__code">
                        {item.item_code}
                      </code>
                    </td>
                    <td>{formatPricingUnit(item)}</td>
                    {levels.map((level) => {
                      const micro = priceForLevel(
                        item,
                        level.key,
                        pricing.default_level
                      );
                      return (
                        <td key={level.key}>
                          {micro === undefined
                            ? '—'
                            : formatMoneyExact(micro, pricing.currency)}
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
      {pricing?.schedule && (
        <ModelPricingScheduleSection schedule={pricing.schedule} />
      )}
    </div>
  );
}

function ModelRestExample({
  model,
  onCopy,
  onSecretError
}: {
  model: PortalModel;
  onCopy: (protocol: string, curl: string, mode: CurlCopyMode) => void;
  onSecretError: (keyName: string) => void;
}) {
  const protocols = model.protocols ?? [];
  const [selectedProtocol, setSelectedProtocol] = useState(() =>
    pickDefaultProtocol(protocols)
  );
  const [apiKeys, setApiKeys] = useState<KeySummary[] | null>(null);
  const [apiKeysLoading, setApiKeysLoading] = useState(false);
  const [selectedKeyId, setSelectedKeyId] = useState<string | undefined>(
    undefined
  );
  const [secretLoading, setSecretLoading] = useState(false);
  const mountedRef = useRef(true);
  const secretCacheRef = useRef<Map<string, string>>(new Map());
  const pendingSecretsRef = useRef<Map<string, Promise<string | null>>>(
    new Map()
  );
  const warnedFailuresRef = useRef<Set<string>>(new Set());
  const gatewayBaseUrl = resolveGatewayPublicBaseUrl();
  const example = buildCurlExample(
    selectedProtocol,
    model.name,
    gatewayBaseUrl
  );
  const protocolOptions = protocols.map((protocol) => ({
    value: protocol,
    label: (
      <Space size={6}>
        <ApiOutlined aria-hidden="true" />
        <span>{protocolLabel(protocol)}</span>
      </Space>
    )
  }));
  const keyOptions = (apiKeys ?? []).map((key) => {
    const available = key.secret_available !== false;
    return {
      value: key.id,
      label: `${key.name} · ${key.key_prefix}…${available ? '' : '（需重建）'}`,
      disabled: !available
    };
  });

  useEffect(() => {
    mountedRef.current = true;
    const secretCache = secretCacheRef.current;
    const pendingSecrets = pendingSecretsRef.current;
    return () => {
      mountedRef.current = false;
      secretCache.clear();
      pendingSecrets.clear();
    };
  }, []);

  const warnSecretFailure = (key: KeySummary) => {
    if (warnedFailuresRef.current.has(key.id)) {
      return;
    }
    warnedFailuresRef.current.add(key.id);
    onSecretError(key.name);
  };

  const fetchSecret = (key: KeySummary): Promise<string | null> => {
    if (
      key.secret_available === false ||
      key.approval_status !== 'approved'
    ) {
      return Promise.resolve(null);
    }
    const cached = secretCacheRef.current.get(key.id);
    if (cached !== undefined) {
      return Promise.resolve(cached);
    }
    const pending = pendingSecretsRef.current.get(key.id);
    if (pending) {
      return pending;
    }
    if (mountedRef.current) {
      setSecretLoading(true);
    }
    const request = getKeySecret(key.id)
      .then((response) => {
        const secret = typeof response?.key === 'string' ? response.key : '';
        if (!secret) {
          return null;
        }
        secretCacheRef.current.set(key.id, secret);
        return secret;
      })
      .catch(() => null)
      .finally(() => {
        pendingSecretsRef.current.delete(key.id);
        if (mountedRef.current) {
          setSecretLoading(pendingSecretsRef.current.size > 0);
        }
      });
    pendingSecretsRef.current.set(key.id, request);
    return request;
  };

  const handleKeyChange = (value?: string) => {
    setSelectedKeyId(value);
    if (!value) {
      return;
    }
    const key = (apiKeys ?? []).find((item) => item.id === value);
    if (!key) {
      return;
    }
    if (key.secret_available === false) {
      warnSecretFailure(key);
      return;
    }
    if (secretCacheRef.current.has(key.id)) {
      return;
    }
    void fetchSecret(key).then((secret) => {
      if (secret === null && mountedRef.current) {
        warnSecretFailure(key);
      }
    });
  };

  const loadApiKeys = async () => {
    if (apiKeys !== null || apiKeysLoading) {
      return;
    }
    setApiKeysLoading(true);
    try {
      const result = await fetchAllPages(
        (page, pageSize) =>
          listKeys({ page, page_size: pageSize, status: 'active' }),
        { pageSize: 100, maxItems: 2000 }
      );
      setApiKeys(
        result.items.filter((key) => key.approval_status === 'approved')
      );
    } catch {
      setApiKeys([]);
    } finally {
      setApiKeysLoading(false);
    }
  };

  const handleCopyExample = async () => {
    if (!example) {
      return;
    }
    const selectedKey = selectedKeyId
      ? (apiKeys ?? []).find((key) => key.id === selectedKeyId)
      : undefined;
    if (!selectedKey) {
      onCopy(selectedProtocol, example, 'no-key');
      return;
    }
    if (selectedKey.secret_available === false) {
      warnSecretFailure(selectedKey);
      onCopy(selectedProtocol, example, 'unavailable');
      return;
    }
    const secret = await fetchSecret(selectedKey);
    if (!mountedRef.current) {
      return;
    }
    if (secret === null) {
      warnSecretFailure(selectedKey);
      onCopy(selectedProtocol, example, 'unavailable');
      return;
    }
    const content = example.split(PLACEHOLDER_API_KEY).join(secret);
    onCopy(selectedProtocol, content, 'key');
  };

  return (
    <div>
      <Typography.Title level={5} className="model-drawer__section-title">
        Rest API 调用示例
      </Typography.Title>
      {protocols.length === 0 ? (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="暂无支持协议"
        />
      ) : (
        <>
          <div className="model-plaza-example-controls">
            <div className="model-plaza-example-control">
              <label htmlFor="model-plaza-protocol-select">协议</label>
              <Select
                id="model-plaza-protocol-select"
                className="model-plaza-example-select"
                value={selectedProtocol}
                options={protocolOptions}
                popupMatchSelectWidth={false}
                onChange={(value) => setSelectedProtocol(value)}
              />
            </div>
            <div className="model-plaza-example-control">
              <label htmlFor="model-plaza-api-key-select">API Key</label>
              <Select
                id="model-plaza-api-key-select"
                className="model-plaza-example-select model-plaza-example-select--key"
                value={selectedKeyId}
                options={keyOptions}
                loading={apiKeysLoading || secretLoading}
                placeholder="选择 API Key（可选）"
                notFoundContent={
                  apiKeysLoading
                    ? '加载中…'
                    : apiKeys !== null
                      ? '暂无可选 Key'
                      : '打开下拉加载 API Key'
                }
                popupMatchSelectWidth={false}
                onOpenChange={(open) => {
                  if (open) {
                    void loadApiKeys();
                  }
                }}
                onChange={handleKeyChange}
              />
            </div>
          </div>
          <div className="model-plaza-example-tags">
            <Tag color="green" bordered={false}>
              API 地址已自动填入
            </Tag>
            <Tag color="green" bordered={false}>
              模型ID已自动填入
            </Tag>
          </div>
          <Typography.Paragraph
            type="secondary"
            className="model-plaza-drawer__hint"
          >
            {exampleHint(gatewayBaseUrl)}
          </Typography.Paragraph>
          {example ? (
            <div className="model-plaza-curl-wrap">
              <pre className="model-plaza-curl">
                <code>{example}</code>
              </pre>
              <Button
                size="small"
                className="model-plaza-curl__copy"
                icon={<CopyOutlined aria-hidden="true" />}
                onClick={handleCopyExample}
              >
                复制 curl
              </Button>
            </div>
          ) : (
            <Typography.Text type="secondary">
              该协议请求示例待补充
            </Typography.Text>
          )}
        </>
      )}
    </div>
  );
}

function ModelDetailContent({
  model,
  onCopy,
  onSecretError,
  onCopyModelName
}: {
  model: PortalModel;
  onCopy: (protocol: string, curl: string, mode: CurlCopyMode) => void;
  onSecretError: (keyName: string) => void;
  onCopyModelName: (modelName: string) => void;
}) {
  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Descriptions column={1} bordered size="small">
        <Descriptions.Item label="模型名称">
          <Space size={4}>
            <span>{model.name}</span>
            <ModelNameCopyButton
              modelName={model.name}
              onCopy={onCopyModelName}
            />
          </Space>
        </Descriptions.Item>
        <Descriptions.Item label="供应商">
          {supplierName(model)}
        </Descriptions.Item>
        <Descriptions.Item label="描述">
          {model.description || '暂无描述'}
        </Descriptions.Item>
        <Descriptions.Item label="输入模态">
          <ModalityTagList modalities={model.input_modalities} />
        </Descriptions.Item>
        <Descriptions.Item label="输出模态">
          <ModalityTagList modalities={model.output_modalities} />
        </Descriptions.Item>
        <Descriptions.Item label="结构化输出">
          <Tag color={model.supports_structured_output ? 'gold' : 'default'}>
            {model.supports_structured_output ? '支持' : '不支持'}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label="工具">
          <Tag color={model.supports_tools ? 'purple' : 'default'}>
            {model.supports_tools ? '支持' : '不支持'}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label="思考模式">
          <Tag color={model.thinking_enabled === false ? 'default' : 'cyan'}>
            {model.thinking_enabled === false ? '关闭' : '开启'}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label="推理强度">
          {formatReasoningEfforts(model.reasoning_efforts)}
        </Descriptions.Item>
        <Descriptions.Item label="最大上下文">
          {formatTokenCount(model.max_context_tokens)}
        </Descriptions.Item>
        <Descriptions.Item label="最大输出">
          {formatTokenCount(model.max_output_tokens)}
        </Descriptions.Item>
      </Descriptions>

      <ModelPricingSection pricing={model.pricing} />

      <ModelRestExample
        model={model}
        onCopy={onCopy}
        onSecretError={onSecretError}
      />
    </Space>
  );
}

function ModelDetailDrawer({
  model,
  onClose,
  onCopy,
  onSecretError,
  onCopyModelName
}: {
  model: PortalModel | null;
  onClose: () => void;
  onCopy: (protocol: string, curl: string, mode: CurlCopyMode) => void;
  onSecretError: (keyName: string) => void;
  onCopyModelName: (modelName: string) => void;
}) {
  return (
    <Drawer
      open={model !== null}
      width={720}
      title={model ? `模型详情 · ${model.name}` : '模型详情'}
      onClose={onClose}
      destroyOnHidden
    >
      {model && (
        <ModelDetailContent
          key={model.id}
          model={model}
          onCopy={onCopy}
          onSecretError={onSecretError}
          onCopyModelName={onCopyModelName}
        />
      )}
    </Drawer>
  );
}

export function ModelPlazaPage() {
  const { notification } = App.useApp();
  const [selectedProviderId, setSelectedProviderId] = useState<string | null>(
    null
  );
  const [minContextTokens, setMinContextTokens] = useState<number | null>(null);
  const [selectedProtocol, setSelectedProtocol] = useState<string | null>(null);
  const [selectedCapabilities, setSelectedCapabilities] = useState<
    CapabilityFilter[]
  >([]);
  const [sortMode, setSortMode] = useState<ModelSortMode>('default');
  const [searchText, setSearchText] = useState('');
  const [selectedModel, setSelectedModel] = useState<PortalModel | null>(null);
  const keyword = searchText.trim().toLowerCase();

  const modelsQuery = useQuery({
    queryKey: ['portal-models'],
    queryFn: () => listPortalModels()
  });
  const allModels: PortalModel[] = modelsQuery.data?.items ?? [];
  const providerOptions = buildProviderOptions(allModels);
  const selectedProvider =
    selectedProviderId === null
      ? null
      : (providerOptions.find(
          (option) => option.provider_id === selectedProviderId
        ) ?? null);
  const activeContextOption =
    CONTEXT_FILTERS.find((option) => option.value === minContextTokens) ??
    CONTEXT_FILTERS[0];
  const activeContextTokens = activeContextOption.value;
  const protocolOptions = Array.from(
    new Set(allModels.flatMap((model) => model.protocols ?? []))
  ).sort(
    (left, right) =>
      protocolLabel(left).localeCompare(protocolLabel(right), 'zh-CN') ||
      left.localeCompare(right)
  );
  const hasFilters =
    selectedProvider !== null ||
    activeContextTokens !== null ||
    selectedProtocol !== null ||
    selectedCapabilities.length > 0 ||
    sortMode !== 'default' ||
    keyword.length > 0;
  const filteredModels = allModels.filter((model) => {
    if (
      selectedProvider &&
      model.provider_id !== selectedProvider.provider_id
    ) {
      return false;
    }
    if (activeContextTokens !== null) {
      if (
        typeof model.max_context_tokens !== 'number' ||
        model.max_context_tokens < activeContextTokens
      ) {
        return false;
      }
    }
    if (
      selectedProtocol !== null &&
      !(model.protocols ?? []).includes(selectedProtocol)
    ) {
      return false;
    }
    if (
      selectedCapabilities.length > 0 &&
      !selectedCapabilities.every((capability) =>
        modelSupportsCapability(model, capability)
      )
    ) {
      return false;
    }
    if (keyword.length > 0) {
      const haystack = [
        model.name,
        supplierName(model),
        model.description ?? ''
      ]
        .join(' ')
        .toLowerCase();
      if (!haystack.includes(keyword)) {
        return false;
      }
    }
    return true;
  });
  const models = [...filteredModels];
  if (sortMode === 'context_desc') {
    models.sort((left, right) => {
      const leftValue =
        typeof left.max_context_tokens === 'number'
          ? left.max_context_tokens
          : null;
      const rightValue =
        typeof right.max_context_tokens === 'number'
          ? right.max_context_tokens
          : null;
      if (leftValue === null && rightValue === null) {
        return 0;
      }
      if (leftValue === null) {
        return 1;
      }
      if (rightValue === null) {
        return -1;
      }
      return rightValue - leftValue;
    });
  } else if (sortMode === 'input_price_asc' || sortMode === 'output_price_asc') {
    const field =
      sortMode === 'input_price_asc'
        ? 'input_per_million_micro'
        : 'output_per_million_micro';
    models.sort((left, right) => {
      const leftValue = modelPriceValue(left, field);
      const rightValue = modelPriceValue(right, field);
      if (leftValue === null && rightValue === null) {
        return 0;
      }
      if (leftValue === null) {
        return 1;
      }
      if (rightValue === null) {
        return -1;
      }
      return leftValue - rightValue;
    });
  }
  const loadError = modelsQuery.isError
    ? describeApiError(modelsQuery.error, '加载模型广场失败')
    : null;

  const clearFilters = () => {
    setSelectedProviderId(null);
    setMinContextTokens(null);
    setSelectedProtocol(null);
    setSelectedCapabilities([]);
    setSortMode('default');
    setSearchText('');
  };

  const toggleCapability = (capability: CapabilityFilter) => {
    setSelectedCapabilities((current) =>
      current.includes(capability)
        ? current.filter((item) => item !== capability)
        : [...current, capability]
    );
  };

  const handleProviderClick = (model: PortalModel) => {
    if (!model.provider_id) {
      return;
    }
    setSelectedProviderId((current) =>
      current === model.provider_id ? null : model.provider_id
    );
  };

  const handleCopyModelName = async (modelName: string) => {
    const result = await copyText(modelName);
    if (!result.ok) {
      notification.error({
        message: '复制失败，请手动复制模型名称',
        description: `${result.error ?? '剪贴板不可用'}；请手动选中模型名称后复制。`,
        placement: 'bottomRight',
        duration: 4
      });
      return;
    }
    notification.success({
      message: '已复制模型名称',
      placement: 'bottomRight',
      duration: 2
    });
  };

  const handleCopyCurl = async (
    protocol: string,
    curl: string,
    mode: CurlCopyMode
  ) => {
    const result = await copyText(curl);
    if (!result.ok) {
      notification.error({
        message: '复制失败，请手动复制 curl 示例',
        description: `${result.error ?? '剪贴板不可用'}；请手动选中代码块内容后复制。`,
        placement: 'bottomRight',
        duration: 4
      });
      return;
    }
    if (mode === 'no-key') {
      notification.warning({
        message: NO_KEY_COPY_WARNING,
        placement: 'bottomRight',
        duration: 3
      });
    } else if (mode === 'unavailable') {
      notification.warning({
        message: SECRET_UNAVAILABLE_COPY_WARNING,
        placement: 'bottomRight',
        duration: 3
      });
    } else {
      notification.success({
        message: `已复制 ${protocolLabel(protocol)} curl 示例`,
        placement: 'bottomRight',
        duration: 2
      });
    }
  };

  const handleSecretError = (keyName: string) => {
    notification.warning({
      message: `无法获取 Key「${keyName}」的完整值，请重新创建 Key 后再试`,
      placement: 'bottomRight',
      duration: 3
    });
  };

  return (
    <PageContainer
      title="模型广场"
      subtitle="查看平台已上架的可用模型及其能力信息"
    >
      <div className="model-plaza-toolbar">
        <Typography.Text type="secondary">
          共 {models.length} 个可用模型
        </Typography.Text>
        {hasFilters && (
          <>
            <span className="model-plaza-toolbar__divider" aria-hidden="true" />
            <Typography.Text type="secondary">当前筛选</Typography.Text>
            {selectedProvider && (
              <Tag color="blue">{`供应商：${selectedProvider.name}`}</Tag>
            )}
            {activeContextTokens !== null && (
              <Tag color="blue">{`上下文：${activeContextOption.label}`}</Tag>
            )}
            {selectedProtocol !== null && (
              <Tag color="blue">{`协议：${protocolLabel(selectedProtocol)}`}</Tag>
            )}
            {selectedCapabilities.map((capability) => (
              <Tag key={capability} color="blue">
                {`能力：${
                  CAPABILITY_FILTERS.find((item) => item.value === capability)
                    ?.label ?? capability
                }`}
              </Tag>
            ))}
            {sortMode !== 'default' && (
              <Tag color="blue">
                {`排序：${
                  SORT_OPTIONS.find((item) => item.value === sortMode)?.label ??
                  sortMode
                }`}
              </Tag>
            )}
            {keyword.length > 0 && (
              <Tag color="blue">{`关键词：${searchText.trim()}`}</Tag>
            )}
            <Button size="small" onClick={clearFilters}>
              清除筛选
            </Button>
          </>
        )}
      </div>
      {loadError && (
        <Alert
          type="error"
          showIcon
          message={loadError.message}
          description={loadError.description}
          style={{ marginBottom: 16 }}
        />
      )}
      <Spin spinning={modelsQuery.isLoading}>
        <div className="model-plaza-layout">
          <aside className="model-plaza-filters" aria-label="模型筛选">
            <div className="model-plaza-filter-group">
              <div className="model-plaza-filter-group__title">搜索模型</div>
              <Input
                allowClear
                value={searchText}
                prefix={<SearchOutlined aria-hidden="true" />}
                placeholder="模型名称 / 供应商"
                aria-label="搜索模型"
                onChange={(event) => setSearchText(event.target.value)}
              />
            </div>
            <div
              className="model-plaza-filter-group"
              role="group"
              aria-label="供应商"
            >
              <div className="model-plaza-filter-group__title">供应商</div>
              <div className="model-plaza-filter-group__options">
                <button
                  type="button"
                  className="model-plaza-pill"
                  aria-pressed={selectedProvider === null}
                  onClick={() => setSelectedProviderId(null)}
                >
                  全部
                </button>
                {providerOptions.map((option) => (
                  <button
                    key={option.provider_id}
                    type="button"
                    className="model-plaza-pill"
                    aria-pressed={
                      selectedProvider?.provider_id === option.provider_id
                    }
                    title={option.name}
                    onClick={() => setSelectedProviderId(option.provider_id)}
                  >
                    {option.name}
                  </button>
                ))}
              </div>
            </div>
            <div
              className="model-plaza-filter-group"
              role="group"
              aria-label="上下文"
            >
              <div className="model-plaza-filter-group__title">上下文</div>
              <div className="model-plaza-filter-group__options">
                {CONTEXT_FILTERS.map((option) => (
                  <button
                    key={option.label}
                    type="button"
                    className="model-plaza-pill"
                    aria-pressed={minContextTokens === option.value}
                    onClick={() => setMinContextTokens(option.value)}
                  >
                    {option.label}
                  </button>
                ))}
              </div>
            </div>
            <div
              className="model-plaza-filter-group"
              role="group"
              aria-label="协议"
            >
              <div className="model-plaza-filter-group__title">协议</div>
              <div className="model-plaza-filter-group__options">
                <button
                  type="button"
                  className="model-plaza-pill"
                  aria-pressed={selectedProtocol === null}
                  onClick={() => setSelectedProtocol(null)}
                >
                  全部
                </button>
                {protocolOptions.map((protocol) => (
                  <button
                    key={protocol}
                    type="button"
                    className="model-plaza-pill"
                    aria-pressed={selectedProtocol === protocol}
                    title={protocol}
                    onClick={() => setSelectedProtocol(protocol)}
                  >
                    {protocolLabel(protocol)}
                  </button>
                ))}
              </div>
            </div>
            <div
              className="model-plaza-filter-group"
              role="group"
              aria-label="能力"
            >
              <div className="model-plaza-filter-group__title">能力</div>
              <div className="model-plaza-filter-group__options">
                {CAPABILITY_FILTERS.map((option) => (
                  <button
                    key={option.value}
                    type="button"
                    className="model-plaza-pill"
                    aria-pressed={selectedCapabilities.includes(option.value)}
                    onClick={() => toggleCapability(option.value)}
                  >
                    {option.label}
                  </button>
                ))}
              </div>
            </div>
            <div className="model-plaza-filter-group">
              <div className="model-plaza-filter-group__title">排序</div>
              <Select
                aria-label="排序"
                value={sortMode}
                options={SORT_OPTIONS.map((option) => ({ ...option }))}
                style={{ width: '100%' }}
                onChange={(value) => setSortMode(value)}
              />
            </div>
          </aside>
          <div className="model-plaza-content">
            {!modelsQuery.isLoading &&
              !loadError &&
              allModels.length === 0 && (
                <Card className="portal-card">
                  <Empty description="暂无已上架模型" />
                </Card>
              )}
            {!modelsQuery.isLoading &&
              !loadError &&
              allModels.length > 0 &&
              models.length === 0 && (
                <Card className="portal-card model-plaza-empty">
                  <Empty description="没有符合筛选条件的模型">
                    <Button onClick={clearFilters}>清除筛选</Button>
                  </Empty>
                </Card>
              )}
            <Row gutter={[16, 16]} className="model-plaza-grid">
              {models.map((model) => {
                const name = supplierName(model);
                const active =
                  selectedProvider?.provider_id === model.provider_id;
                const contextBadge =
                  typeof model.max_context_tokens === 'number'
                    ? formatTokenCount(model.max_context_tokens)
                    : null;
                const badge =
                  contextBadge ??
                  (model.thinking_enabled !== false ? '思考' : null);
                const pricing = model.pricing;
                return (
                  <Col xs={24} md={12} xxl={8} key={model.id}>
                    <Card
                      className="portal-card model-plaza-card"
                      hoverable
                      tabIndex={0}
                      role="button"
                      aria-label={`查看模型详情 ${model.name}`}
                      onClick={() => setSelectedModel(model)}
                      onKeyDown={(event) => {
                        if (event.target !== event.currentTarget) {
                          return;
                        }
                        if (event.key === 'Enter' || event.key === ' ') {
                          event.preventDefault();
                          setSelectedModel(model);
                        }
                      }}
                    >
                      <div className="model-plaza-card__body">
                        <div className="model-plaza-card__header">
                          <div
                            className="model-plaza-avatar"
                            style={{ backgroundColor: avatarColor(name) }}
                            aria-hidden="true"
                          >
                            {avatarInitial(name)}
                          </div>
                          <div className="model-plaza-card__heading">
                            <div className="model-plaza-card__title-row">
                              <Typography.Title
                                level={4}
                                className="model-plaza-card__title"
                              >
                                {model.name}
                              </Typography.Title>
                              <ModelNameCopyButton
                                modelName={model.name}
                                onCopy={handleCopyModelName}
                              />
                            </div>
                            <Button
                              type="link"
                              size="small"
                              className="model-plaza-card__provider-link"
                              aria-pressed={active}
                              title={
                                active
                                  ? `取消按供应商「${name}」筛选`
                                  : `按供应商「${name}」筛选`
                              }
                              onClick={(event) => {
                                event.stopPropagation();
                                handleProviderClick(model);
                              }}
                            >
                              {name}
                            </Button>
                          </div>
                          {badge && (
                            <span
                              className="model-plaza-card__badge"
                              title={
                                contextBadge
                                  ? '模型上下文长度'
                                  : '思考模式：开启'
                              }
                            >
                              {badge}
                            </span>
                          )}
                        </div>
                        <Typography.Paragraph
                          className="model-plaza-card__description"
                          title={model.description || undefined}
                        >
                          {model.description || '暂无描述'}
                        </Typography.Paragraph>
                        <div className="model-plaza-card__capabilities">
                          <div className="model-plaza-capability-row">
                            <span className="model-plaza-capability-label">
                              模态
                            </span>
                            <div className="model-plaza-capability-value">
                              <span className="model-plaza-card__modality">
                                <span className="model-plaza-card__field-label">
                                  输入
                                </span>
                                <ModalityTagList
                                  modalities={model.input_modalities}
                                  soft
                                />
                              </span>
                              <span
                                className="model-plaza-card__modality-arrow"
                                aria-hidden="true"
                              >
                                →
                              </span>
                              <span className="model-plaza-card__modality">
                                <span className="model-plaza-card__field-label">
                                  输出
                                </span>
                                <ModalityTagList
                                  modalities={model.output_modalities}
                                  soft
                                />
                              </span>
                            </div>
                          </div>
                          {(model.supports_tools ||
                            model.supports_structured_output ||
                            model.thinking_enabled === true) && (
                            <div className="model-plaza-capability-row">
                              <span className="model-plaza-capability-label">
                                能力
                              </span>
                              <div className="model-plaza-capability-value">
                                {model.supports_tools && (
                                  <Tag
                                    bordered={false}
                                    className="model-plaza-card__capability-tag"
                                  >
                                    工具
                                  </Tag>
                                )}
                                {model.supports_structured_output && (
                                  <Tag
                                    bordered={false}
                                    className="model-plaza-card__capability-tag"
                                  >
                                    结构化输出
                                  </Tag>
                                )}
                                {model.thinking_enabled === true && (
                                  <Tag
                                    bordered={false}
                                    className="model-plaza-card__capability-tag model-plaza-card__capability-tag--thinking"
                                  >
                                    思考
                                  </Tag>
                                )}
                              </div>
                            </div>
                          )}
                        </div>
                        <div className="model-plaza-card__footer">
                          <div className="model-plaza-card__pricing">
                            {hasCardPricing(pricing) ? (
                              <>
                                <span className="model-plaza-card__price">
                                  {formatCardPriceLine(
                                    '输入',
                                    pricing.input_per_million_micro,
                                    pricing
                                  )}
                                </span>
                                <span className="model-plaza-card__price">
                                  {formatCardPriceLine(
                                    '输出',
                                    pricing.output_per_million_micro,
                                    pricing
                                  )}
                                </span>
                              </>
                            ) : (
                              <span className="model-plaza-card__price model-plaza-card__price--empty">
                                价格待配置
                              </span>
                            )}
                            {pricing?.schedule && (
                              <Tag
                                color="blue"
                                bordered={false}
                                className="model-plaza-card__schedule-tag"
                              >
                                分时计价
                              </Tag>
                            )}
                          </div>
                          <Button
                            type="link"
                            className="model-plaza-card__detail-link"
                            onClick={(event) => {
                              event.stopPropagation();
                              setSelectedModel(model);
                            }}
                          >
                            查看详情 &gt;
                          </Button>
                        </div>
                      </div>
                    </Card>
                  </Col>
                );
              })}
            </Row>
          </div>
        </div>
      </Spin>
      <ModelDetailDrawer
        model={selectedModel}
        onClose={() => setSelectedModel(null)}
        onCopy={(protocol, curl, mode) => {
          void handleCopyCurl(protocol, curl, mode);
        }}
        onSecretError={handleSecretError}
        onCopyModelName={(modelName) => {
          void handleCopyModelName(modelName);
        }}
      />
    </PageContainer>
  );
}
