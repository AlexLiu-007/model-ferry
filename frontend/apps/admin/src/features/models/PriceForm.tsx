import {
  Alert,
  Button,
  Card,
  Col,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Switch,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import type { BillingItemSummary } from '../../api/billingItems';
import type { BillingSchedule } from '../../api/billingSchedules';
import type { ModelAliasSummary } from '../../api/models';
import type {
  ModelPriceItem,
  ModelPriceSummary,
  PriceItemCostMode,
  PriceItemStatus,
  PriceTierScheme
} from '../../api/prices';
import {
  CURRENCY_OPTIONS,
  MAX_PER_UNITS,
  MAX_PRICE_VALUE,
  PRICE_UNIT_HELPER,
  SUPPORTED_CURRENCIES
} from './constants';

export interface PriceFormValues {
  alias_id: string;
  currency: string;
  tier_scheme: PriceTierScheme;
  schedule_id: string | null;
  items: ModelPriceItem[];
}

interface ConditionDraft {
  dimension: string;
  op: string;
  value: string;
  plain: boolean;
}

interface LevelDraft {
  key: string;
  conditions: ConditionDraft[];
}

interface ItemDraft {
  item_code: string;
  per_units: number | null;
  sale: (number | null)[];
  cost: (number | null)[];
  cost_mode: PriceItemCostMode;
  cost_mapping_text: string;
  status: PriceItemStatus;
}

interface PriceFormProps {
  record: ModelPriceSummary | null;
  alias: ModelAliasSummary;
  billingItems: BillingItemSummary[];
  schedules: BillingSchedule[];
  submitting: boolean;
  onSubmit: (values: PriceFormValues) => Promise<void>;
  onCancel?: () => void;
}

const YUAN_TO_MICRO = 1_000_000;
const MAX_PRICE_YUAN = MAX_PRICE_VALUE / YUAN_TO_MICRO;
const PRICE_ERROR_MESSAGE = `金额需为 0 到 ${MAX_PRICE_YUAN} 元之间（最多 6 位小数）`;

const yuanToMicro = (yuan: number | null | undefined): number | null => {
  const value = yuan ?? 0;
  if (!Number.isFinite(value) || value < 0 || value > MAX_PRICE_YUAN) {
    return null;
  }
  const micro = Math.round(value * YUAN_TO_MICRO);
  if (micro < 0 || micro > MAX_PRICE_VALUE) {
    return null;
  }
  if (Math.abs(value * YUAN_TO_MICRO - micro) > 1e-3) {
    return null;
  }
  return micro;
};

const microToYuan = (micro: number | null | undefined): number =>
  (micro ?? 0) / YUAN_TO_MICRO;

const formatYuanInput = (
  value: string | number | null | undefined,
  info: { userTyping: boolean; input: string }
): string => {
  if (value === null || value === undefined) {
    return '';
  }
  const text = String(value);
  if (info.userTyping) {
    return text;
  }
  if (!text.includes('.') || !/^-?\d+(\.\d+)?$/.test(text)) {
    return text;
  }
  return text.replace(/0+$/, '').replace(/\.$/, '');
};

const LEVEL_DIMENSION_OPTIONS = [
  { label: 'context', value: 'context' },
  { label: 'pixels', value: 'pixels' },
  { label: 'resolution', value: 'resolution' },
  { label: 'service_tier', value: 'service_tier' }
];

const LEVEL_OP_OPTIONS = [
  { label: '<=', value: '<=' },
  { label: '<', value: '<' },
  { label: '>=', value: '>=' },
  { label: '>', value: '>' },
  { label: '==', value: '==' },
  { label: 'in', value: 'in' }
];

const COST_MODE_OPTIONS = [
  { label: 'computed（按成本价）', value: 'computed' },
  { label: 'mapped（按映射）', value: 'mapped' }
];

const ITEM_STATUS_OPTIONS = [
  { label: '启用', value: 'active' },
  { label: '停用', value: 'disabled' }
];

const parseCondition = (dimension: string, raw: unknown): ConditionDraft => {
  const condition = typeof raw === 'string' ? raw : String(raw ?? '');
  const base = { dimension, plain: false };
  if (condition.startsWith('<=')) {
    return { ...base, op: '<=', value: condition.slice(2) };
  }
  if (condition.startsWith('>=')) {
    return { ...base, op: '>=', value: condition.slice(2) };
  }
  if (condition.startsWith('==')) {
    return { ...base, op: '==', value: condition.slice(2) };
  }
  if (condition.startsWith('<')) {
    return { ...base, op: '<', value: condition.slice(1) };
  }
  if (condition.startsWith('>')) {
    return { ...base, op: '>', value: condition.slice(1) };
  }
  if (condition.startsWith('in[') && condition.endsWith(']')) {
    return { ...base, op: 'in', value: condition.slice(3, -1) };
  }
  return {
    dimension,
    op: '==',
    value: condition,
    plain: typeof raw === 'string'
  };
};

const parseTierDrafts = (
  scheme: PriceTierScheme | undefined
): { conditional: LevelDraft[]; defaultKey: string } => {
  const levels = scheme?.levels ?? [];
  if (levels.length === 0) {
    return { conditional: [], defaultKey: 'default' };
  }
  const conditional = levels.slice(0, -1).map((level) => ({
    key: level.key,
    conditions: Object.entries(level.when ?? {}).map(([dimension, raw]) =>
      parseCondition(dimension, raw)
    )
  }));
  return {
    conditional,
    defaultKey: levels[levels.length - 1]?.key || 'default'
  };
};

const priceKeysFor = (
  conditional: LevelDraft[],
  defaultKey: string
): string[] => [
  ...conditional.map((level) => level.key),
  defaultKey || 'default'
];

const parseItemDrafts = (
  items: ModelPriceItem[] | undefined,
  conditional: LevelDraft[],
  defaultKey: string
): ItemDraft[] => {
  const keys = priceKeysFor(conditional, defaultKey);
  const source: ModelPriceItem[] =
    items && items.length > 0
      ? items
      : [
          {
            item_code: '',
            per_units: 1_000_000,
            prices: { default: 0 },
            cost_prices: { default: 0 },
            cost_mode: 'computed',
            cost_mapping: {},
            status: 'active'
          }
        ];
  return source.map((item) => ({
    item_code: item.item_code,
    per_units: item.per_units ?? 1_000_000,
    sale: keys.map((key) =>
      microToYuan(item.prices?.[key] ?? item.prices?.default ?? 0)
    ),
    cost: keys.map((key) =>
      microToYuan(item.cost_prices?.[key] ?? item.cost_prices?.default ?? 0)
    ),
    cost_mode: item.cost_mode ?? 'computed',
    cost_mapping_text: JSON.stringify(item.cost_mapping ?? {}, null, 2),
    status: item.status ?? 'active'
  }));
};

export function PriceForm({
  record,
  alias,
  billingItems,
  schedules,
  submitting,
  onSubmit,
  onCancel
}: PriceFormProps) {
  const isEdit = record !== null;
  const [currency, setCurrency] = useState('CNY');
  const [conditionalLevels, setConditionalLevels] = useState<LevelDraft[]>([]);
  const [defaultKey, setDefaultKey] = useState('default');
  const [dimensions, setDimensions] = useState<
    PriceTierScheme['dimensions'] | undefined
  >(undefined);
  const [scheduleEnabled, setScheduleEnabled] = useState(false);
  const [scheduleId, setScheduleId] = useState<string | undefined>(undefined);
  const [items, setItems] = useState<ItemDraft[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const nextTier = parseTierDrafts(record?.tier_scheme);
    const recordCurrency = record?.currency;
    setCurrency(
      recordCurrency &&
        (SUPPORTED_CURRENCIES as readonly string[]).includes(recordCurrency)
        ? recordCurrency
        : 'CNY'
    );
    setConditionalLevels(nextTier.conditional);
    setDefaultKey(nextTier.defaultKey);
    setDimensions(record?.tier_scheme?.dimensions);
    setScheduleEnabled(Boolean(record?.schedule_id));
    setScheduleId(record?.schedule_id ?? undefined);
    setItems(
      parseItemDrafts(record?.items, nextTier.conditional, nextTier.defaultKey)
    );
    setError(null);
  }, [record]);

  const itemOptions = billingItems.map((item) => ({
    label: `${item.code}（${item.name}）`,
    value: item.code
  }));
  for (const item of items) {
    if (
      item.item_code &&
      !itemOptions.some((option) => option.value === item.item_code)
    ) {
      itemOptions.push({ label: item.item_code, value: item.item_code });
    }
  }

  const scheduleOptions = schedules.map((schedule) => ({
    label: schedule.name,
    value: schedule.id
  }));
  if (
    record?.schedule_id &&
    record.schedule_name &&
    !scheduleOptions.some((option) => option.value === record.schedule_id)
  ) {
    scheduleOptions.unshift({
      label: record.schedule_name,
      value: record.schedule_id
    });
  }

  const priceKeys = priceKeysFor(conditionalLevels, defaultKey);

  const addLevel = () => {
    const insertIndex = conditionalLevels.length;
    setConditionalLevels((current) => [
      ...current,
      {
        key: '',
        conditions: [{ dimension: '', op: '<=', value: '', plain: false }]
      }
    ]);
    setItems((current) =>
      current.map((item) => {
        const sale = [...item.sale];
        const cost = [...item.cost];
        sale.splice(insertIndex, 0, 0);
        cost.splice(insertIndex, 0, 0);
        return { ...item, sale, cost };
      })
    );
  };

  const removeLevel = (index: number) => {
    setConditionalLevels((current) =>
      current.filter((_, idx) => idx !== index)
    );
    setItems((current) =>
      current.map((item) => ({
        ...item,
        sale: item.sale.filter((_, idx) => idx !== index),
        cost: item.cost.filter((_, idx) => idx !== index)
      }))
    );
  };

  const moveLevel = (index: number, offset: -1 | 1) => {
    const targetIndex = index + offset;
    if (targetIndex < 0 || targetIndex >= conditionalLevels.length) {
      return;
    }
    setConditionalLevels((current) => {
      const next = [...current];
      [next[index], next[targetIndex]] = [next[targetIndex], next[index]];
      return next;
    });
    setItems((current) =>
      current.map((item) => {
        const sale = [...item.sale];
        const cost = [...item.cost];
        [sale[index], sale[targetIndex]] = [sale[targetIndex], sale[index]];
        [cost[index], cost[targetIndex]] = [cost[targetIndex], cost[index]];
        return { ...item, sale, cost };
      })
    );
  };

  const updateLevel = (index: number, patch: Partial<LevelDraft>) => {
    setConditionalLevels((current) =>
      current.map((level, idx) =>
        idx === index ? { ...level, ...patch } : level
      )
    );
  };

  const addCondition = (levelIndex: number) => {
    setConditionalLevels((current) =>
      current.map((level, idx) =>
        idx === levelIndex
          ? {
              ...level,
              conditions: [
                ...level.conditions,
                { dimension: '', op: '<=', value: '', plain: false }
              ]
            }
          : level
      )
    );
  };

  const removeCondition = (levelIndex: number, conditionIndex: number) => {
    setConditionalLevels((current) =>
      current.map((level, idx) =>
        idx === levelIndex
          ? {
              ...level,
              conditions: level.conditions.filter(
                (_, condIdx) => condIdx !== conditionIndex
              )
            }
          : level
      )
    );
  };

  const updateCondition = (
    levelIndex: number,
    conditionIndex: number,
    patch: Partial<ConditionDraft>
  ) => {
    setConditionalLevels((current) =>
      current.map((level, idx) =>
        idx === levelIndex
          ? {
              ...level,
              conditions: level.conditions.map((condition, condIdx) =>
                condIdx === conditionIndex
                  ? { ...condition, ...patch }
                  : condition
              )
            }
          : level
      )
    );
  };

  const addItem = () => {
    setItems((current) => [
      ...current,
      {
        item_code: '',
        per_units: 1_000_000,
        sale: priceKeys.map(() => 0),
        cost: priceKeys.map(() => 0),
        cost_mode: 'computed',
        cost_mapping_text: '{}',
        status: 'active'
      }
    ]);
  };

  const updateItem = (index: number, patch: Partial<ItemDraft>) => {
    setItems((current) =>
      current.map((item, idx) => (idx === index ? { ...item, ...patch } : item))
    );
  };

  const updateItemPrice = (
    index: number,
    field: 'sale' | 'cost',
    valueIndex: number,
    value: number | null
  ) => {
    setItems((current) =>
      current.map((item, idx) => {
        if (idx !== index) {
          return item;
        }
        const nextArray = [...item[field]];
        nextArray[valueIndex] = value;
        return { ...item, [field]: nextArray };
      })
    );
  };

  const validateAndBuild = (): PriceFormValues | string => {
    const normalizedCurrency = currency.trim().toUpperCase();
    if (
      !(SUPPORTED_CURRENCIES as readonly string[]).includes(normalizedCurrency)
    ) {
      return '币种仅支持人民币（CNY）或美元（USD）';
    }

    const builtLevels: PriceTierScheme['levels'] = [];
    const levelKeys = new Set<string>();
    for (let index = 0; index < conditionalLevels.length; index += 1) {
      const level = conditionalLevels[index];
      const key = level.key.trim();
      if (!key) {
        return `请填写条件档位 ${index + 1} 的 key`;
      }
      if (levelKeys.has(key)) {
        return `档位 key 不能重复：${key}`;
      }
      levelKeys.add(key);
      const when: Record<string, unknown> = {};
      if (level.conditions.length === 0) {
        return `条件档位 ${index + 1} 需添加至少一个条件`;
      }
      for (const condition of level.conditions) {
        const dimension = condition.dimension;
        if (!dimension) {
          return `请选择条件档位 ${index + 1} 的条件维度`;
        }
        if (Object.prototype.hasOwnProperty.call(when, dimension)) {
          return `条件档位 ${index + 1} 的条件维度不能重复：${dimension}`;
        }
        const value = condition.value.trim();
        if (!value) {
          return `请填写条件档位 ${index + 1} 的条件值`;
        }
        if (condition.op === 'in') {
          when[dimension] = `in[${value}]`;
        } else if (condition.op === '==' && condition.plain) {
          when[dimension] = value;
        } else {
          when[dimension] = `${condition.op}${value}`;
        }
      }
      builtLevels.push({ key, when });
    }
    const defaultKeyTrimmed = defaultKey.trim();
    if (!defaultKeyTrimmed) {
      return '请填写默认档 key';
    }
    if (levelKeys.has(defaultKeyTrimmed)) {
      return `档位 key 不能重复：${defaultKeyTrimmed}`;
    }
    levelKeys.add(defaultKeyTrimmed);
    if (
      !(conditionalLevels.length === 0 && defaultKeyTrimmed === 'default')
    ) {
      builtLevels.push({ key: defaultKeyTrimmed, when: {} });
    }
    const normalizedPriceKeys = [
      ...conditionalLevels.map((level) => level.key.trim()),
      defaultKeyTrimmed
    ];

    if (scheduleEnabled && !scheduleId) {
      return '请选择时段规则';
    }

    if (items.length === 0) {
      return '至少配置一个计量项价格';
    }
    const builtItems: ModelPriceItem[] = [];
    const itemCodes = new Set<string>();
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index];
      if (!item.item_code) {
        return `请选择第 ${index + 1} 行计量项`;
      }
      if (itemCodes.has(item.item_code)) {
        return `计量项不能重复：${item.item_code}`;
      }
      itemCodes.add(item.item_code);
      if (
        item.per_units === null ||
        !Number.isInteger(item.per_units) ||
        item.per_units <= 0
      ) {
        return `第 ${index + 1} 行 per_units 需为 1 到 ${MAX_PER_UNITS} 的整数`;
      }
      if (item.per_units > MAX_PER_UNITS) {
        return `第 ${index + 1} 行 per_units 需为 1 到 ${MAX_PER_UNITS} 的整数`;
      }
      const prices: Record<string, number> = {};
      const costPrices: Record<string, number> = {};
      for (
        let valueIndex = 0;
        valueIndex < normalizedPriceKeys.length;
        valueIndex += 1
      ) {
        const key = normalizedPriceKeys[valueIndex];
        const saleMicro = yuanToMicro(item.sale[valueIndex] ?? 0);
        const costMicro = yuanToMicro(item.cost[valueIndex] ?? 0);
        if (saleMicro === null) {
          return `第 ${index + 1} 行售价：${PRICE_ERROR_MESSAGE}`;
        }
        if (costMicro === null) {
          return `第 ${index + 1} 行成本：${PRICE_ERROR_MESSAGE}`;
        }
        prices[key] = saleMicro;
        costPrices[key] = costMicro;
      }
      let costMapping: Record<string, unknown> = {};
      if (item.cost_mode === 'mapped') {
        try {
          const parsed: unknown = JSON.parse(item.cost_mapping_text);
          if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            return `第 ${index + 1} 行成本映射需为 JSON 对象`;
          }
          costMapping = parsed as Record<string, unknown>;
        } catch {
          return `第 ${index + 1} 行成本映射 JSON 格式不正确`;
        }
      }
      builtItems.push({
        item_code: item.item_code,
        per_units: item.per_units,
        prices,
        cost_prices: costPrices,
        cost_mode: item.cost_mode,
        cost_mapping: costMapping,
        status: item.status
      });
    }

    return {
      alias_id: alias.id,
      currency: normalizedCurrency,
      tier_scheme: {
        ...(dimensions !== undefined ? { dimensions } : {}),
        levels: builtLevels
      },
      schedule_id: scheduleEnabled ? scheduleId ?? null : null,
      items: builtItems
    };
  };

  const handleSubmit = () => {
    const result = validateAndBuild();
    if (typeof result === 'string') {
      setError(result);
      return;
    }
    setError(null);
    void onSubmit(result);
  };

  return (
    <div>
      <Typography.Paragraph type="secondary" style={{ marginBottom: 12 }}>
        {PRICE_UNIT_HELPER}
      </Typography.Paragraph>
      {error && (
        <Alert
          type="error"
          showIcon
          message={error}
          style={{ marginBottom: 12 }}
        />
      )}
      <Row gutter={12}>
        <Col span={12}>
          <div className="mf-field-label">模型别名</div>
          <Input
            disabled
            aria-label="价格模型别名"
            value={
              alias.owned_by ? `${alias.name}（${alias.owned_by}）` : alias.name
            }
          />
        </Col>
        <Col span={12}>
          <div className="mf-field-label">币种</div>
          <Select
            style={{ width: '100%' }}
            value={currency}
            options={CURRENCY_OPTIONS}
            onChange={setCurrency}
            aria-label="币种"
          />
        </Col>
      </Row>

      <Card
        size="small"
        title="档位（tier_scheme）"
        style={{ marginTop: 16 }}
      >
        <Typography.Paragraph type="secondary">
          档位按从上到下匹配，命中第一个条件即用该档价格；未命中任何条件用默认档（无条件，放最后）
        </Typography.Paragraph>
        <Typography.Text strong>条件档位</Typography.Text>
        {conditionalLevels.length === 0 && (
          <Typography.Paragraph type="secondary" style={{ marginTop: 4 }}>
            暂无条件档位；未命中条件时将使用下方默认档。
          </Typography.Paragraph>
        )}
        {conditionalLevels.map((level, index) => (
          <div key={index} style={{ marginTop: 8, marginBottom: 8 }}>
            <Row gutter={8} align="middle">
              <Col span={8}>
                <Input
                  value={level.key}
                  onChange={(event) =>
                    updateLevel(index, { key: event.target.value })
                  }
                  placeholder="条件档位 key（如 long-context）"
                  aria-label={`档位键 ${index + 1}`}
                />
              </Col>
              <Col span={6}>
                <Button
                  size="small"
                  onClick={() => addCondition(index)}
                  aria-label={`添加档位条件 ${index + 1}`}
                >
                  添加条件
                </Button>
              </Col>
              <Col span={5}>
                <Space size="small">
                  <Button
                    size="small"
                    disabled={index === 0}
                    onClick={() => moveLevel(index, -1)}
                    aria-label={`上移档位 ${index + 1}`}
                  >
                    上移
                  </Button>
                  <Button
                    size="small"
                    disabled={index === conditionalLevels.length - 1}
                    onClick={() => moveLevel(index, 1)}
                    aria-label={`下移档位 ${index + 1}`}
                  >
                    下移
                  </Button>
                </Space>
              </Col>
              <Col span={5}>
                <Button
                  size="small"
                  danger
                  onClick={() => removeLevel(index)}
                  aria-label={`删除档位 ${index + 1}`}
                >
                  删除档位
                </Button>
              </Col>
            </Row>
            {level.conditions.map((condition, conditionIndex) => (
              <Row
                gutter={8}
                key={conditionIndex}
                align="middle"
                style={{ marginTop: 4, paddingLeft: 16 }}
              >
                <Col span={5}>
                  <Select
                    style={{ width: '100%' }}
                    value={condition.dimension || undefined}
                    options={LEVEL_DIMENSION_OPTIONS}
                    onChange={(value) =>
                      updateCondition(index, conditionIndex, {
                        dimension: value
                      })
                    }
                    aria-label={`档位维度 ${index + 1}-${conditionIndex + 1}`}
                    placeholder="条件维度"
                  />
                </Col>
                <Col span={4}>
                  <Select
                    style={{ width: '100%' }}
                    value={condition.op}
                    options={LEVEL_OP_OPTIONS}
                    onChange={(value) =>
                      updateCondition(index, conditionIndex, { op: value })
                    }
                    aria-label={`档位运算符 ${index + 1}-${conditionIndex + 1}`}
                  />
                </Col>
                <Col span={8}>
                  <Input
                    value={condition.value}
                    onChange={(event) =>
                      updateCondition(index, conditionIndex, {
                        value: event.target.value
                      })
                    }
                    placeholder="条件值（in 用逗号分隔）"
                    aria-label={`档位条件值 ${index + 1}-${conditionIndex + 1}`}
                  />
                </Col>
                <Col span={7}>
                  <Button
                    size="small"
                    danger
                    disabled={level.conditions.length <= 1}
                    onClick={() => removeCondition(index, conditionIndex)}
                    aria-label={`删除档位条件 ${index + 1}-${conditionIndex + 1}`}
                  >
                    删除条件
                  </Button>
                </Col>
              </Row>
            ))}
          </div>
        ))}
        <Button size="small" onClick={addLevel}>
          添加档位
        </Button>
        <div
          style={{
            marginTop: 16,
            padding: 12,
            border: '1px solid #E3ECF7',
            borderRadius: 8
          }}
        >
          <Typography.Text strong>默认档（无条件，最后匹配）</Typography.Text>
          <div className="mf-field-label" style={{ marginTop: 8 }}>
            默认档 key
          </div>
          <Input
            value={defaultKey}
            onChange={(event) => setDefaultKey(event.target.value)}
            placeholder="default"
            aria-label="默认档键"
          />
          <Typography.Paragraph
            type="secondary"
            style={{ marginTop: 4, marginBottom: 0 }}
          >
            无条件（未命中条件档位时使用；不可添加条件、不可删除）
          </Typography.Paragraph>
        </div>
      </Card>

      <Card size="small" title="时段规则" style={{ marginTop: 16 }}>
        <Space direction="vertical" style={{ width: '100%' }} size={8}>
          <Space>
            <Switch
              aria-label="启用时段规则"
              checked={scheduleEnabled}
              onChange={(checked) => {
                setScheduleEnabled(checked);
                if (!checked) {
                  setScheduleId(undefined);
                }
              }}
            />
            <span>启用时段规则</span>
          </Space>
          {scheduleEnabled && (
            <Select
              showSearch
              optionFilterProp="label"
              style={{ width: '100%' }}
              value={scheduleId}
              options={scheduleOptions}
              onChange={setScheduleId}
              aria-label="时段规则"
              placeholder="选择时段规则"
            />
          )}
          <Typography.Text type="secondary">
            时段规则在 定价与限流 → 时段规则 维护
          </Typography.Text>
        </Space>
      </Card>

      <Card size="small" title="计量项价格（items）" style={{ marginTop: 16 }}>
        {items.map((item, index) => (
          <Card
            key={index}
            size="small"
            title={`计量项 ${index + 1}`}
            style={{ marginBottom: 8 }}
            extra={
              items.length > 1 ? (
                <Button
                  size="small"
                  danger
                  onClick={() =>
                    setItems((current) =>
                      current.filter((_, idx) => idx !== index)
                    )
                  }
                  aria-label={`删除计量项 ${index + 1}`}
                >
                  删除
                </Button>
              ) : null
            }
          >
            <Row gutter={8}>
              <Col span={8}>
                <div className="mf-field-label">计量项</div>
                <Select
                  showSearch
                  optionFilterProp="label"
                  style={{ width: '100%' }}
                  value={item.item_code || undefined}
                  options={itemOptions}
                  onChange={(value) => updateItem(index, { item_code: value })}
                  aria-label={`计量项 ${index + 1}`}
                  placeholder="选择计量项"
                />
              </Col>
              <Col span={6}>
                <div className="mf-field-label">per_units（每 N 单位）</div>
                <InputNumber
                  style={{ width: '100%' }}
                  precision={0}
                  value={item.per_units}
                  onChange={(value) => updateItem(index, { per_units: value })}
                  aria-label={`per_units ${index + 1}`}
                />
              </Col>
              <Col span={5}>
                <div className="mf-field-label">成本模式</div>
                <Select
                  style={{ width: '100%' }}
                  value={item.cost_mode}
                  options={COST_MODE_OPTIONS}
                  onChange={(value) =>
                    updateItem(index, {
                      cost_mode: value as PriceItemCostMode
                    })
                  }
                  aria-label={`成本模式 ${index + 1}`}
                />
              </Col>
              <Col span={5}>
                <div className="mf-field-label">状态</div>
                <Select
                  style={{ width: '100%' }}
                  value={item.status}
                  options={ITEM_STATUS_OPTIONS}
                  onChange={(value) =>
                    updateItem(index, { status: value as PriceItemStatus })
                  }
                  aria-label={`计量项状态 ${index + 1}`}
                />
              </Col>
            </Row>
            <Row gutter={8} style={{ marginTop: 8 }}>
              {priceKeys.map((priceKey, valueIndex) => (
                <Col span={12} key={`${priceKey}-${valueIndex}`}>
                  <Space style={{ width: '100%' }} direction="vertical" size={4}>
                    <div className="mf-field-label">
                      售价（{priceKey}）· 元
                    </div>
                    <InputNumber
                      style={{ width: '100%' }}
                      precision={6}
                      step={0.000001}
                      min={0}
                      max={MAX_PRICE_YUAN}
                      formatter={formatYuanInput}
                      value={item.sale[valueIndex] ?? 0}
                      onChange={(value) =>
                        updateItemPrice(index, 'sale', valueIndex, value)
                      }
                      aria-label={`售价 ${priceKey} ${index + 1}`}
                    />
                    <div className="mf-field-label">
                      成本（{priceKey}）· 元
                    </div>
                    <InputNumber
                      style={{ width: '100%' }}
                      precision={6}
                      step={0.000001}
                      min={0}
                      max={MAX_PRICE_YUAN}
                      formatter={formatYuanInput}
                      value={item.cost[valueIndex] ?? 0}
                      onChange={(value) =>
                        updateItemPrice(index, 'cost', valueIndex, value)
                      }
                      aria-label={`成本 ${priceKey} ${index + 1}`}
                    />
                  </Space>
                </Col>
              ))}
            </Row>
            {item.cost_mode === 'mapped' && (
              <div style={{ marginTop: 8 }}>
                <div className="mf-field-label">成本映射（JSON）</div>
                <Input.TextArea
                  rows={3}
                  value={item.cost_mapping_text}
                  onChange={(event) =>
                    updateItem(index, {
                      cost_mapping_text: event.target.value
                    })
                  }
                  aria-label={`成本映射 JSON ${index + 1}`}
                  placeholder='{"sources":[],"currency":"USD"}'
                />
              </div>
            )}
          </Card>
        ))}
        <Button size="small" onClick={addItem}>
          添加计量项
        </Button>
      </Card>

      <Space style={{ marginTop: 16 }}>
        {onCancel && (
          <Button onClick={onCancel} disabled={submitting}>
            取消
          </Button>
        )}
        <Button type="primary" loading={submitting} onClick={handleSubmit}>
          {isEdit ? '保存修改' : '创建'}
        </Button>
      </Space>
    </div>
  );
}
