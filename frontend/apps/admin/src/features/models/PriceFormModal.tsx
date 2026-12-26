import {
  Alert,
  Button,
  Card,
  Col,
  Input,
  InputNumber,
  Modal,
  Row,
  Select,
  Space,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import type { BillingItemSummary } from '../../api/billingItems';
import type { ModelAliasSummary } from '../../api/models';
import type {
  ModelPriceItem,
  ModelPriceSummary,
  PriceItemCostMode,
  PriceItemStatus,
  PriceRuleAppliesTo,
  PriceSchedule,
  PriceScheduleRule,
  PriceTierScheme
} from '../../api/prices';
import {
  MAX_PER_UNITS,
  MAX_PRICE_VALUE,
  PRICE_UNIT_HELPER
} from './constants';

export interface PriceFormValues {
  alias_id: string;
  currency: string;
  tier_scheme: PriceTierScheme;
  schedule: PriceSchedule;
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

interface RuleDraft {
  key: string;
  days: string;
  daysIsArray: boolean;
  time: string;
  timeIsArray: boolean;
  holiday: '' | 'exclude' | 'only' | 'ignore';
  multiplier_bp: number | null;
  applies_to?: PriceRuleAppliesTo;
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

interface PriceFormModalProps {
  open: boolean;
  record: ModelPriceSummary | null;
  models: ModelAliasSummary[];
  billingItems: BillingItemSummary[];
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: PriceFormValues) => Promise<void>;
}

const PRICE_ERROR_MESSAGE = `金额需为 0 到 ${MAX_PRICE_VALUE} 之间的整数（micro）`;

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

const HOLIDAY_OPTIONS = [
  { label: '不限制', value: '' },
  { label: '排除节假日（exclude）', value: 'exclude' },
  { label: '仅节假日（only）', value: 'only' },
  { label: '忽略节假日（ignore）', value: 'ignore' }
];

const APPLIES_TO_OPTIONS = [
  { label: '售价与成本', value: 'both' },
  { label: '仅售价', value: 'sale' },
  { label: '仅成本', value: 'cost' }
];

const COST_MODE_OPTIONS = [
  { label: 'computed（按成本价）', value: 'computed' },
  { label: 'mapped（按映射）', value: 'mapped' }
];

const ITEM_STATUS_OPTIONS = [
  { label: '启用', value: 'active' },
  { label: '停用', value: 'disabled' }
];

const parseCondition = (
  dimension: string,
  raw: unknown
): ConditionDraft => {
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

const parseLevelDrafts = (scheme: PriceTierScheme | undefined): LevelDraft[] => {
  const levels = scheme?.levels ?? [];
  return levels.map((level, index) => {
    const isLast = index === levels.length - 1;
    const entries = Object.entries(level.when ?? {});
    return {
      key: level.key,
      conditions: isLast
        ? []
        : entries.map(([dimension, raw]) => parseCondition(dimension, raw))
    };
  });
};

const parseRuleListField = (
  value: unknown
): { text: string; isArray: boolean } => {
  if (Array.isArray(value)) {
    return {
      text: value.map((item) => String(item)).join(','),
      isArray: true
    };
  }
  if (value === undefined || value === null) {
    return { text: '', isArray: false };
  }
  return { text: String(value), isArray: false };
};

const parseRuleDrafts = (schedule: PriceSchedule | undefined): RuleDraft[] => {
  const rules: PriceScheduleRule[] = schedule?.rules ?? [];
  return rules.map((rule) => {
    const days = parseRuleListField(rule.when?.days);
    const time = parseRuleListField(rule.when?.time);
    return {
      key: rule.key ?? '',
      days: days.text,
      daysIsArray: days.isArray,
      time: time.text,
      timeIsArray: time.isArray,
      holiday:
        (rule.when?.holiday as RuleDraft['holiday'] | undefined) ?? '',
      multiplier_bp: rule.multiplier_bp ?? 10000,
      applies_to: rule.applies_to
    };
  });
};

const priceKeysFor = (levels: LevelDraft[]): string[] =>
  levels.length > 0 ? levels.map((level) => level.key) : ['default'];

const parseItemDrafts = (
  items: ModelPriceItem[] | undefined,
  levels: LevelDraft[]
): ItemDraft[] => {
  const keys = priceKeysFor(levels);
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
    sale: keys.map(
      (key) => item.prices?.[key] ?? item.prices?.default ?? 0
    ),
    cost: keys.map(
      (key) => item.cost_prices?.[key] ?? item.cost_prices?.default ?? 0
    ),
    cost_mode: item.cost_mode ?? 'computed',
    cost_mapping_text: JSON.stringify(item.cost_mapping ?? {}, null, 2),
    status: item.status ?? 'active'
  }));
};

const emptyRule = (): RuleDraft => ({
  key: '',
  days: '',
  daysIsArray: false,
  time: '',
  timeIsArray: false,
  holiday: '',
  multiplier_bp: 10000,
  applies_to: 'both'
});

const DAY_TOKENS: Record<string, true> = {
  '*': true,
  'mon-fri': true,
  'sat-sun': true,
  mon: true,
  tue: true,
  wed: true,
  thu: true,
  fri: true,
  sat: true,
  sun: true
};

const TIME_PATTERN = /^\d{2}:\d{2}-\d{2}:\d{2}$/;

const splitListField = (
  text: string,
  keepArray: boolean
): string[] | null => {
  const trimmed = text.trim();
  if (!trimmed) {
    return null;
  }
  const parts = trimmed
    .split(',')
    .map((part) => part.trim())
    .filter((part) => part.length > 0);
  return keepArray || parts.length > 1 ? parts : [trimmed];
};

export function PriceFormModal({
  open,
  record,
  models,
  billingItems,
  submitting,
  onCancel,
  onSubmit
}: PriceFormModalProps) {
  const isEdit = record !== null;
  const [aliasId, setAliasId] = useState<string | undefined>(undefined);
  const [currency, setCurrency] = useState('USD');
  const [levels, setLevels] = useState<LevelDraft[]>([]);
  const [dimensions, setDimensions] = useState<
    PriceTierScheme['dimensions'] | undefined
  >(undefined);
  const [timezone, setTimezone] = useState('Asia/Shanghai');
  const [holidayCalendar, setHolidayCalendar] = useState('CN');
  const [rules, setRules] = useState<RuleDraft[]>([]);
  const [items, setItems] = useState<ItemDraft[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    const nextLevels = parseLevelDrafts(record?.tier_scheme);
    setAliasId(record?.alias_id ?? undefined);
    setCurrency(record?.currency ?? 'USD');
    setLevels(nextLevels);
    setDimensions(record?.tier_scheme?.dimensions);
    setTimezone(
      record ? record.schedule?.timezone ?? '' : 'Asia/Shanghai'
    );
    setHolidayCalendar(
      record ? record.schedule?.holiday_calendar ?? '' : 'CN'
    );
    setRules(parseRuleDrafts(record?.schedule));
    setItems(parseItemDrafts(record?.items, nextLevels));
    setError(null);
  }, [open, record]);

  const aliasOptions = models.map((model) => ({
    label: model.owned_by
      ? `${model.name}（${model.owned_by}）`
      : model.name,
    value: model.id
  }));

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

  const priceKeys = priceKeysFor(levels);

  const addLevel = () => {
    setLevels((current) => [
      ...current,
      {
        key: '',
        conditions: [
          { dimension: '', op: '<=', value: '', plain: false }
        ]
      }
    ]);
    setItems((current) =>
      current.map((item) => {
        if (levels.length === 0) {
          return item;
        }
        return {
          ...item,
          sale: [...item.sale, 0],
          cost: [...item.cost, 0]
        };
      })
    );
  };

  const removeLevel = (index: number) => {
    setLevels((current) => current.filter((_, idx) => idx !== index));
    setItems((current) =>
      current.map((item) => {
        if (levels.length <= 1) {
          return {
            ...item,
            sale: [item.sale[0] ?? 0],
            cost: [item.cost[0] ?? 0]
          };
        }
        return {
          ...item,
          sale: item.sale.filter((_, idx) => idx !== index),
          cost: item.cost.filter((_, idx) => idx !== index)
        };
      })
    );
  };

  const updateLevel = (index: number, patch: Partial<LevelDraft>) => {
    setLevels((current) =>
      current.map((level, idx) =>
        idx === index ? { ...level, ...patch } : level
      )
    );
  };

  const addCondition = (levelIndex: number) => {
    setLevels((current) =>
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
    setLevels((current) =>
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
    setLevels((current) =>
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

  const addRule = () => {
    setRules((current) => [...current, emptyRule()]);
  };

  const updateRule = (index: number, patch: Partial<RuleDraft>) => {
    setRules((current) =>
      current.map((rule, idx) => (idx === index ? { ...rule, ...patch } : rule))
    );
  };

  const removeRule = (index: number) => {
    setRules((current) => current.filter((_, idx) => idx !== index));
  };

  const validateAndBuild = (): PriceFormValues | string => {
    if (!aliasId) {
      return '请选择模型别名';
    }
    const normalizedCurrency = currency.trim().toUpperCase();
    if (!/^[A-Z]{3}$/.test(normalizedCurrency)) {
      return '币种需为 3 位大写字母（如 USD）';
    }

    const builtLevels: PriceTierScheme['levels'] = [];
    const levelKeys = new Set<string>();
    for (let index = 0; index < levels.length; index += 1) {
      const level = levels[index];
      const key = level.key.trim();
      if (!key) {
        return `请填写档位 ${index + 1} 的 key`;
      }
      if (levelKeys.has(key)) {
        return `档位 key 不能重复：${key}`;
      }
      levelKeys.add(key);
      const isLast = index === levels.length - 1;
      if (isLast) {
        builtLevels.push({ key, when: {} });
        continue;
      }
      const when: Record<string, unknown> = {};
      if (level.conditions.length === 0) {
        return `档位 ${index + 1} 需添加至少一个条件`;
      }
      for (const condition of level.conditions) {
        const dimension = condition.dimension;
        if (!dimension) {
          return `请选择档位 ${index + 1} 的条件维度`;
        }
        if (Object.prototype.hasOwnProperty.call(when, dimension)) {
          return `档位 ${index + 1} 的条件维度不能重复：${dimension}`;
        }
        const value = condition.value.trim();
        if (!value) {
          return `请填写档位 ${index + 1} 的条件值`;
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

    const builtRules: PriceScheduleRule[] = [];
    for (let index = 0; index < rules.length; index += 1) {
      const rule = rules[index];
      const when: PriceScheduleRule['when'] = {};
      const days = splitListField(rule.days, rule.daysIsArray);
      if (days) {
        for (const day of days) {
          if (!DAY_TOKENS[day]) {
            return `时段规则 ${index + 1} 的星期格式不正确（*、mon-fri、sat-sun 或 mon..sun）`;
          }
        }
        when.days = days.length > 1 || rule.daysIsArray ? days : days[0];
      }
      const timeParts = splitListField(rule.time, rule.timeIsArray);
      if (timeParts) {
        for (const windowText of timeParts) {
          if (!TIME_PATTERN.test(windowText)) {
            return `时段规则 ${index + 1} 的时间格式需为 HH:MM-HH:MM`;
          }
        }
        when.time =
          timeParts.length > 1 || rule.timeIsArray
            ? timeParts
            : timeParts[0];
      }
      if (rule.holiday) {
        when.holiday = rule.holiday;
      }
      const multiplier = rule.multiplier_bp;
      if (
        multiplier === null ||
        !Number.isInteger(multiplier) ||
        multiplier < 0 ||
        multiplier > 1_000_000
      ) {
        return `时段规则 ${index + 1} 的倍率 bp 需为 0 到 1000000 的整数`;
      }
      if (index === rules.length - 1 && Object.keys(when).length > 0) {
        return '最后一条时段规则必须为无条件默认规则（星期/时间/节假日留空）';
      }
      builtRules.push({
        ...(rule.key.trim() ? { key: rule.key.trim() } : {}),
        when,
        multiplier_bp: multiplier,
        ...(rule.applies_to ? { applies_to: rule.applies_to } : {})
      });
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
      for (let valueIndex = 0; valueIndex < priceKeys.length; valueIndex += 1) {
        const key = priceKeys[valueIndex];
        const saleValue = item.sale[valueIndex] ?? 0;
        const costValue = item.cost[valueIndex] ?? 0;
        if (
          !Number.isInteger(saleValue) ||
          saleValue < 0 ||
          saleValue > MAX_PRICE_VALUE
        ) {
          return `第 ${index + 1} 行售价：${PRICE_ERROR_MESSAGE}`;
        }
        if (
          !Number.isInteger(costValue) ||
          costValue < 0 ||
          costValue > MAX_PRICE_VALUE
        ) {
          return `第 ${index + 1} 行成本：${PRICE_ERROR_MESSAGE}`;
        }
        prices[key] = saleValue;
        costPrices[key] = costValue;
      }
      let costMapping: Record<string, unknown> = {};
      if (item.cost_mode === 'mapped') {
        try {
          const parsed: unknown = JSON.parse(item.cost_mapping_text);
          if (
            !parsed ||
            typeof parsed !== 'object' ||
            Array.isArray(parsed)
          ) {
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

    const schedule: PriceSchedule = {
      ...(timezone.trim() ? { timezone: timezone.trim() } : {}),
      ...(holidayCalendar.trim()
        ? { holiday_calendar: holidayCalendar.trim() }
        : {}),
      ...(builtRules.length > 0 ? { rules: builtRules } : {})
    };

    return {
      alias_id: aliasId,
      currency: normalizedCurrency,
      tier_scheme: {
        ...(dimensions !== undefined ? { dimensions } : {}),
        levels: builtLevels
      },
      schedule,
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
    <Modal
      open={open}
      title={isEdit ? '编辑模型价格' : '新建模型价格'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={handleSubmit}
      onCancel={onCancel}
      width={960}
      destroyOnHidden
      styles={{ body: { maxHeight: '65vh', overflowY: 'auto' } }}
    >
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
          <Select
            showSearch
            optionFilterProp="label"
            style={{ width: '100%' }}
            value={aliasId}
            disabled={isEdit}
            options={aliasOptions}
            onChange={setAliasId}
            aria-label="价格模型别名"
            placeholder="选择模型别名"
          />
        </Col>
        <Col span={12}>
          <div className="mf-field-label">币种</div>
          <Input
            maxLength={3}
            value={currency}
            onChange={(event) => setCurrency(event.target.value)}
            autoComplete="off"
            aria-label="币种"
            placeholder="如 USD"
          />
        </Col>
      </Row>

      <Card
        size="small"
        title="档位（tier_scheme）"
        style={{ marginTop: 16 }}
      >
        {levels.length === 0 && (
          <Typography.Paragraph type="secondary">
            未配置档位时，各计量项使用 default 价格。
          </Typography.Paragraph>
        )}
        {levels.map((level, index) => {
          const isLast = index === levels.length - 1;
          return (
            <div key={index} style={{ marginBottom: 8 }}>
              <Row gutter={8} align="middle">
                <Col span={8}>
                  <Input
                    value={level.key}
                    onChange={(event) =>
                      updateLevel(index, { key: event.target.value })
                    }
                    placeholder="档位 key（如 base）"
                    aria-label={`档位键 ${index + 1}`}
                  />
                </Col>
                <Col span={12}>
                  {isLast ? (
                    <Typography.Text type="secondary">
                      默认档（无条件）
                    </Typography.Text>
                  ) : (
                    <Button
                      size="small"
                      onClick={() => addCondition(index)}
                      aria-label={`添加档位条件 ${index + 1}`}
                    >
                      添加条件
                    </Button>
                  )}
                </Col>
                <Col span={4}>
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
              {!isLast &&
                level.conditions.map((condition, conditionIndex) => (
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
                        onClick={() => removeCondition(index, conditionIndex)}
                        aria-label={`删除档位条件 ${index + 1}-${conditionIndex + 1}`}
                      >
                        删除条件
                      </Button>
                    </Col>
                  </Row>
                ))}
            </div>
          );
        })}
        <Button size="small" onClick={addLevel}>
          添加档位
        </Button>
      </Card>

      <Card size="small" title="时段（schedule）" style={{ marginTop: 16 }}>
        <Row gutter={12}>
          <Col span={12}>
            <div className="mf-field-label">时区</div>
            <Input
              value={timezone}
              onChange={(event) => setTimezone(event.target.value)}
              aria-label="时段时区"
              placeholder="Asia/Shanghai"
            />
          </Col>
          <Col span={12}>
            <div className="mf-field-label">节假日日历</div>
            <Input
              value={holidayCalendar}
              onChange={(event) => setHolidayCalendar(event.target.value)}
              aria-label="节假日日历"
              placeholder="CN"
            />
          </Col>
        </Row>
        <div style={{ marginTop: 12 }}>
          {rules.map((rule, index) => (
            <Card
              key={index}
              size="small"
              title={`时段规则 ${index + 1}`}
              style={{ marginBottom: 8 }}
              extra={
                <Button
                  size="small"
                  danger
                  onClick={() => removeRule(index)}
                  aria-label={`删除时段规则 ${index + 1}`}
                >
                  删除
                </Button>
              }
            >
              <Row gutter={8}>
                <Col span={8}>
                  <div className="mf-field-label">规则 key（可选）</div>
                  <Input
                    value={rule.key}
                    onChange={(event) =>
                      updateRule(index, { key: event.target.value })
                    }
                    aria-label={`时段规则键 ${index + 1}`}
                  />
                </Col>
                <Col span={8}>
                  <div className="mf-field-label">星期（days）</div>
                  <Input
                    value={rule.days}
                    onChange={(event) =>
                      updateRule(index, { days: event.target.value })
                    }
                    placeholder="* / mon-fri / sat-sun；多个用逗号分隔"
                    aria-label={`时段规则星期 ${index + 1}`}
                  />
                </Col>
                <Col span={8}>
                  <div className="mf-field-label">时间窗（time）</div>
                  <Input
                    value={rule.time}
                    onChange={(event) =>
                      updateRule(index, { time: event.target.value })
                    }
                    placeholder="HH:MM-HH:MM；多个用逗号分隔"
                    aria-label={`时段规则时间 ${index + 1}`}
                  />
                </Col>
                <Col span={8} style={{ marginTop: 8 }}>
                  <div className="mf-field-label">节假日（holiday）</div>
                  <Select
                    style={{ width: '100%' }}
                    value={rule.holiday}
                    options={HOLIDAY_OPTIONS}
                    onChange={(value) =>
                      updateRule(index, {
                        holiday: value as RuleDraft['holiday']
                      })
                    }
                    aria-label={`时段规则节假日 ${index + 1}`}
                  />
                </Col>
                <Col span={8} style={{ marginTop: 8 }}>
                  <div className="mf-field-label">倍率（bp）</div>
                  <InputNumber
                    style={{ width: '100%' }}
                    precision={0}
                    value={rule.multiplier_bp}
                    onChange={(value) =>
                      updateRule(index, { multiplier_bp: value })
                    }
                    aria-label={`时段规则倍率bp ${index + 1}`}
                  />
                </Col>
                <Col span={8} style={{ marginTop: 8 }}>
                  <div className="mf-field-label">适用范围</div>
                  <Select
                    style={{ width: '100%' }}
                    value={rule.applies_to ?? 'both'}
                    options={APPLIES_TO_OPTIONS}
                    onChange={(value) =>
                      updateRule(index, {
                        applies_to: value as PriceRuleAppliesTo
                      })
                    }
                    aria-label={`时段规则适用范围 ${index + 1}`}
                  />
                </Col>
              </Row>
            </Card>
          ))}
          <Button size="small" onClick={addRule}>
            添加时段规则
          </Button>
        </div>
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
                  onChange={(value) =>
                    updateItem(index, { item_code: value })
                  }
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
                  onChange={(value) =>
                    updateItem(index, { per_units: value })
                  }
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
                      售价（{priceKey}）· micro
                    </div>
                    <InputNumber
                      style={{ width: '100%' }}
                      precision={0}
                      value={item.sale[valueIndex] ?? 0}
                      onChange={(value) =>
                        updateItemPrice(index, 'sale', valueIndex, value)
                      }
                      aria-label={`售价 ${priceKey} ${index + 1}`}
                    />
                    <div className="mf-field-label">
                      成本（{priceKey}）· micro
                    </div>
                    <InputNumber
                      style={{ width: '100%' }}
                      precision={0}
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
    </Modal>
  );
}
