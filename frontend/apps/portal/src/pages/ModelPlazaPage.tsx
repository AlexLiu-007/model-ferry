import {
  ApiOutlined,
  CopyOutlined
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
import { useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { listKeys, type KeySummary } from '../api/keys';
import {
  listPortalModels,
  type PortalModel,
  type PortalModelModality,
  type PortalModelPricing,
  type PortalPricingItem,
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
  '#1f2a44',
  '#23395d',
  '#2b3a55',
  '#1b3b3a',
  '#3b2f4a',
  '#3a2c24'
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

const PLACEHOLDER_BASE_URL = 'https://api.example.com';
const PLACEHOLDER_API_KEY = '$API_KEY';
const PLACEHOLDER_HINT =
  `示例中的 ${PLACEHOLDER_BASE_URL} 为占位网关地址，请替换为实际网关地址；` +
  `${PLACEHOLDER_API_KEY} 为占位 API Key，可在下方临时粘贴完整 API Key 后复制示例自动替换，仅保存在当前页面内存、不落盘。`;
const PLACEHOLDER_KEY_COPY_WARNING =
  '已复制占位示例，粘贴完整 Key 后复制将自动替换';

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

function currencySymbol(currency: string): string {
  if (currency === 'CNY') {
    return '¥';
  }
  if (currency === 'USD') {
    return '$';
  }
  return `${currency} `;
}

function formatMicroAmount(micro: number): string {
  return (micro / 1_000_000).toLocaleString('en-US', {
    maximumFractionDigits: 4,
    minimumFractionDigits: 0,
    useGrouping: true
  });
}

function formatPriceValue(micro: number, currency: string): string {
  return `${currencySymbol(currency)}${formatMicroAmount(micro)}`;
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
  return `${label}：${formatPriceValue(micro, pricing.currency)} / M Tokens`;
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

function buildCurlExample(protocol: string, modelName: string): string | null {
  const model = JSON.stringify(modelName);
  const curl = (args: {
    path: string;
    headers: string[];
    body: string;
  }): string => {
    const lines = [
      `curl -X POST ${PLACEHOLDER_BASE_URL}${args.path} \\`,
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
                            : formatPriceValue(micro, pricing.currency)}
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
    </div>
  );
}

function ModelRestExample({
  model,
  onCopy
}: {
  model: PortalModel;
  onCopy: (protocol: string, curl: string, placeholderOnly: boolean) => void;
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
  const [pastedApiKey, setPastedApiKey] = useState('');
  const example = buildCurlExample(selectedProtocol, model.name);
  const protocolOptions = protocols.map((protocol) => ({
    value: protocol,
    label: (
      <Space size={6}>
        <ApiOutlined aria-hidden="true" />
        <span>{protocolLabel(protocol)}</span>
      </Space>
    )
  }));
  const keyOptions = (apiKeys ?? []).map((key) => ({
    value: key.id,
    label: `${key.name} · ${key.key_prefix}…`
  }));

  const loadApiKeys = async () => {
    if (apiKeys !== null || apiKeysLoading) {
      return;
    }
    setApiKeysLoading(true);
    try {
      const response = await listKeys({
        page: 1,
        page_size: 100,
        status: 'active'
      });
      setApiKeys(response.items);
    } catch {
      setApiKeys([]);
    } finally {
      setApiKeysLoading(false);
    }
  };

  const handleCopyExample = () => {
    if (!example) {
      return;
    }
    const hasPastedKey = pastedApiKey.length > 0;
    const content = hasPastedKey
      ? example.split(PLACEHOLDER_API_KEY).join(pastedApiKey)
      : example;
    onCopy(selectedProtocol, content, !hasPastedKey);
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
              <label htmlFor="model-plaza-format-select">格式</label>
              <Select
                id="model-plaza-format-select"
                className="model-plaza-example-select model-plaza-example-select--format"
                value="curl"
                options={[{ value: 'curl', label: 'cURL' }]}
              />
            </div>
            <div className="model-plaza-example-control">
              <label htmlFor="model-plaza-api-key-select">API Key</label>
              <Select
                id="model-plaza-api-key-select"
                className="model-plaza-example-select model-plaza-example-select--key"
                value={selectedKeyId}
                options={keyOptions}
                loading={apiKeysLoading}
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
                onChange={(value) => setSelectedKeyId(value)}
              />
            </div>
            <div className="model-plaza-example-control model-plaza-example-control--paste">
              <label htmlFor="model-plaza-api-key-paste">
                临时粘贴完整 API Key
              </label>
              <Input.Password
                id="model-plaza-api-key-paste"
                aria-label="临时粘贴完整 API Key"
                className="model-plaza-key-paste"
                placeholder="粘贴完整 API Key（仅当前页面内存，不落盘）"
                autoComplete="off"
                value={pastedApiKey}
                onChange={(event) => setPastedApiKey(event.target.value)}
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
            {PLACEHOLDER_HINT}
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
  onCopyModelName
}: {
  model: PortalModel;
  onCopy: (protocol: string, curl: string, placeholderOnly: boolean) => void;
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

      <ModelRestExample model={model} onCopy={onCopy} />
    </Space>
  );
}

function ModelDetailDrawer({
  model,
  onClose,
  onCopy,
  onCopyModelName
}: {
  model: PortalModel | null;
  onClose: () => void;
  onCopy: (protocol: string, curl: string, placeholderOnly: boolean) => void;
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
  const [selectedModel, setSelectedModel] = useState<PortalModel | null>(null);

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
  const hasFilters = selectedProvider !== null || activeContextTokens !== null;
  const models = allModels.filter((model) => {
    if (
      selectedProvider &&
      model.provider_id !== selectedProvider.provider_id
    ) {
      return false;
    }
    if (activeContextTokens !== null) {
      return (
        typeof model.max_context_tokens === 'number' &&
        model.max_context_tokens >= activeContextTokens
      );
    }
    return true;
  });
  const loadError = modelsQuery.isError
    ? describeApiError(modelsQuery.error, '加载模型广场失败')
    : null;

  const clearFilters = () => {
    setSelectedProviderId(null);
    setMinContextTokens(null);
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
    if (!navigator.clipboard?.writeText) {
      return;
    }
    try {
      await navigator.clipboard.writeText(modelName);
      notification.success({
        message: '已复制模型名称',
        placement: 'bottomRight',
        duration: 2
      });
    } catch {
      // 复制失败时静默降级，用户可手动选择模型名称复制。
    }
  };

  const handleCopyCurl = async (
    protocol: string,
    curl: string,
    placeholderOnly: boolean
  ) => {
    if (!navigator.clipboard?.writeText) {
      return;
    }
    try {
      await navigator.clipboard.writeText(curl);
      if (placeholderOnly) {
        notification.warning({
          message: PLACEHOLDER_KEY_COPY_WARNING,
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
    } catch {
      // 复制失败时静默降级，用户可手动选择代码块复制。
    }
  };

  return (
    <PageContainer
      title="模型广场"
      subtitle="查看平台已上架的可用模型及其能力信息"
    >
      {hasFilters && (
        <div className="model-plaza-toolbar">
          <Typography.Text type="secondary">当前筛选</Typography.Text>
          {selectedProvider && (
            <Tag color="blue">{`供应商：${selectedProvider.name}`}</Tag>
          )}
          {activeContextTokens !== null && (
            <Tag color="blue">{`上下文：${activeContextOption.label}`}</Tag>
          )}
          <Button size="small" onClick={clearFilters}>
            清除筛选
          </Button>
        </div>
      )}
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
                  <Col xs={24} md={12} xl={8} key={model.id}>
                    <Card
                      className="portal-card model-plaza-card"
                      hoverable
                      onClick={() => setSelectedModel(model)}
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
                        <div className="model-plaza-card__tags">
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
                          {model.thinking_enabled !== false && (
                            <Tag
                              bordered={false}
                              className="model-plaza-card__capability-tag"
                            >
                              思考
                            </Tag>
                          )}
                        </div>
                        <Typography.Text
                          type="secondary"
                          className="model-plaza-card__reasoning"
                        >
                          推理强度：
                          {formatReasoningEfforts(model.reasoning_efforts)}
                        </Typography.Text>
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
        onCopy={(protocol, curl, placeholderOnly) => {
          void handleCopyCurl(protocol, curl, placeholderOnly);
        }}
        onCopyModelName={(modelName) => {
          void handleCopyModelName(modelName);
        }}
      />
    </PageContainer>
  );
}
