import type {
  EntryProtocol,
  ModelAliasStatus,
  ModelModality,
  ReasoningEffort
} from '../../api/models';

export const STATUS_LABELS = {
  active: '启用',
  disabled: '停用'
} as const;

export const STATUS_OPTIONS: {
  label: string;
  value: ModelAliasStatus;
}[] = [
  { label: STATUS_LABELS.active, value: 'active' },
  { label: STATUS_LABELS.disabled, value: 'disabled' }
];

export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export const MODEL_NAME_PATTERN = /^[A-Za-z0-9._:/-]+$/;

export const MODEL_ALIAS_NAME_PATTERN = /^[a-z0-9][a-z0-9._/-]{0,63}$/i;

export const MODALITY_LABELS: Record<ModelModality, string> = {
  text: '文本',
  image: '图片',
  audio: '音频',
  video: '视频'
};

export const MODALITY_OPTIONS: {
  label: string;
  value: ModelModality;
}[] = (Object.keys(MODALITY_LABELS) as ModelModality[]).map((value) => ({
  label: MODALITY_LABELS[value],
  value
}));

export const MAX_TOKEN_LIMIT = 10_000_000;

export const REASONING_EFFORT_OPTIONS: {
  label: ReasoningEffort;
  value: ReasoningEffort;
}[] = [
  { label: 'low', value: 'low' },
  { label: 'medium', value: 'medium' },
  { label: 'high', value: 'high' },
  { label: 'xhigh', value: 'xhigh' },
  { label: 'max', value: 'max' }
];

const REASONING_EFFORT_ORDER: ReasoningEffort[] =
  REASONING_EFFORT_OPTIONS.map((option) => option.value);

export const DEFAULT_REASONING_EFFORTS: ReasoningEffort[] = [
  ...REASONING_EFFORT_ORDER
];

export const normalizeReasoningEfforts = (
  efforts: readonly ReasoningEffort[] | null | undefined
): ReasoningEffort[] => {
  const selected = new Set(efforts ?? []);
  return REASONING_EFFORT_ORDER.filter((effort) => selected.has(effort));
};

export const ENTRY_PROTOCOL_LABELS: Record<EntryProtocol, string> = {
  openai_chat: 'OpenAI Chat',
  openai_responses: 'OpenAI Responses',
  anthropic_messages: 'Anthropic Messages',
  gemini_generate_content: 'Gemini generateContent'
};

export const ENTRY_PROTOCOL_OPTIONS: {
  label: string;
  value: EntryProtocol;
}[] = (Object.keys(ENTRY_PROTOCOL_LABELS) as EntryProtocol[]).map(
  (value) => ({
    label: ENTRY_PROTOCOL_LABELS[value],
    value
  })
);

const ENTRY_PROTOCOL_ORDER: EntryProtocol[] = ENTRY_PROTOCOL_OPTIONS.map(
  (option) => option.value
);

export const DEFAULT_ENTRY_PROTOCOLS: EntryProtocol[] = [
  'openai_chat',
  'openai_responses',
  'anthropic_messages',
  'gemini_generate_content'
];

export const normalizeEntryProtocols = (
  protocols: readonly EntryProtocol[] | null | undefined
): EntryProtocol[] => {
  const selected = new Set(protocols ?? []);
  return ENTRY_PROTOCOL_ORDER.filter((protocol) => selected.has(protocol));
};

export const DEFAULT_CAPABILITIES = {
  input_modalities: ['text'] as ModelModality[],
  output_modalities: ['text'] as ModelModality[],
  supports_structured_output: false,
  supports_tools: false,
  max_context_tokens: 1_000_000 as number | null,
  max_output_tokens: 128_000 as number | null,
  thinking_enabled: true,
  reasoning_efforts: [...DEFAULT_REASONING_EFFORTS],
  entry_protocols: [...DEFAULT_ENTRY_PROTOCOLS]
};

export const formatTokenCount = (
  value: number | null | undefined
): string => {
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
};

export const formatChannelHost = (baseUrl: string | null | undefined): string => {
  if (!baseUrl) {
    return '';
  }
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
};

export const CURRENCY_OPTIONS = [
  { label: '人民币（CNY）', value: 'CNY' },
  { label: '美元（USD）', value: 'USD' }
];

export const PRICE_UNIT_HELPER =
  '价格以定价币种元为单位输入（最多 6 位小数，1 元 = 1,000,000 micro，按 per_units 计价）';

export const SUPPORTED_CURRENCIES = ['CNY', 'USD'] as const;

export const MAX_PRICE_VALUE = 1_000_000_000_000_000;

export const MAX_PER_UNITS = 1_000_000_000;

export const MAX_MARKUP_BP = 100_000;

export const MULTIPLIER_MIN = 0.0001;

export const MULTIPLIER_MAX = 10.0;

export const formatMultiplier = (multiplierBp: number): string => {
  if (!Number.isFinite(multiplierBp)) {
    return '—';
  }
  const value = (multiplierBp / 10000)
    .toFixed(4)
    .replace(/0+$/, '')
    .replace(/\.$/, '');
  return `${value}×`;
};
