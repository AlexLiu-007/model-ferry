import {
  Button,
  Card,
  Col,
  Input,
  InputNumber,
  Row,
  Select
} from 'antd';
import type {
  PriceRuleAppliesTo,
  PriceScheduleRule
} from '../../api/prices';

export interface RuleDraft {
  key: string;
  days: string;
  daysIsArray: boolean;
  time: string;
  timeIsArray: boolean;
  multiplier: number | null;
  applies_to?: PriceRuleAppliesTo;
}

const APPLIES_TO_OPTIONS = [
  { label: '售价与成本', value: 'both' },
  { label: '仅售价', value: 'sale' },
  { label: '仅成本', value: 'cost' }
];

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

export const emptyRule = (): RuleDraft => ({
  key: '',
  days: '',
  daysIsArray: false,
  time: '',
  timeIsArray: false,
  multiplier: 1,
  applies_to: 'both'
});

export const parseRuleDrafts = (
  rules: PriceScheduleRule[] | undefined
): RuleDraft[] =>
  (rules ?? []).map((rule) => {
    const days = parseRuleListField(rule.when?.days);
    const time = parseRuleListField(rule.when?.time);
    return {
      key: rule.key ?? '',
      days: days.text,
      daysIsArray: days.isArray,
      time: time.text,
      timeIsArray: time.isArray,
      multiplier: (rule.multiplier_bp ?? 10000) / 10000,
      applies_to: rule.applies_to
    };
  });

export const buildScheduleRules = (
  rules: RuleDraft[],
  options: { requireAtLeastOne?: boolean } = {}
): PriceScheduleRule[] | string => {
  if (options.requireAtLeastOne && rules.length === 0) {
    return '至少添加一条时段规则';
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
    const multiplier = rule.multiplier;
    if (
      multiplier === null ||
      !Number.isFinite(multiplier) ||
      multiplier < 0 ||
      multiplier > 100
    ) {
      return `时段规则 ${index + 1} 的倍率需为 0 到 100 的数字`;
    }
    builtRules.push({
      ...(rule.key.trim() ? { key: rule.key.trim() } : {}),
      when,
      multiplier_bp: Math.round(multiplier * 10000),
      ...(rule.applies_to ? { applies_to: rule.applies_to } : {})
    });
  }
  return builtRules;
};

interface ScheduleRulesEditorProps {
  rules: RuleDraft[];
  disabled?: boolean;
  onChange: (rules: RuleDraft[]) => void;
}

export function ScheduleRulesEditor({
  rules,
  disabled = false,
  onChange
}: ScheduleRulesEditorProps) {
  const addRule = () => {
    onChange([...rules, emptyRule()]);
  };

  const updateRule = (index: number, patch: Partial<RuleDraft>) => {
    onChange(
      rules.map((rule, idx) => (idx === index ? { ...rule, ...patch } : rule))
    );
  };

  const removeRule = (index: number) => {
    onChange(rules.filter((_, idx) => idx !== index));
  };

  return (
    <div>
      {rules.map((rule, index) => (
        <Card
          key={index}
          size="small"
          title={`时段规则 ${index + 1}`}
          style={{ marginBottom: 8 }}
          extra={
            !disabled ? (
              <Button
                size="small"
                danger
                onClick={() => removeRule(index)}
                aria-label={`删除时段规则 ${index + 1}`}
              >
                删除
              </Button>
            ) : null
          }
        >
          <Row gutter={8}>
            <Col span={8}>
              <div className="mf-field-label">规则 key（可选）</div>
              <Input
                value={rule.key}
                disabled={disabled}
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
                disabled={disabled}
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
                disabled={disabled}
                onChange={(event) =>
                  updateRule(index, { time: event.target.value })
                }
                placeholder="HH:MM-HH:MM；多个用逗号分隔"
                aria-label={`时段规则时间 ${index + 1}`}
              />
            </Col>
            <Col span={8} style={{ marginTop: 8 }}>
              <div className="mf-field-label">倍率（1=原价，2=2 倍）</div>
              <InputNumber
                style={{ width: '100%' }}
                min={0}
                max={100}
                step={0.1}
                disabled={disabled}
                value={rule.multiplier}
                formatter={(value, info) => {
                  if (info.userTyping) {
                    return info.input;
                  }
                  if (value === null || value === undefined) {
                    return '';
                  }
                  const numeric = Number(value);
                  if (!Number.isFinite(numeric)) {
                    return '';
                  }
                  return String(numeric)
                    .replace(/(\.\d*?)0+$/, '$1')
                    .replace(/\.$/, '');
                }}
                onChange={(value) =>
                  updateRule(index, {
                    multiplier:
                      typeof value === 'number' && Number.isFinite(value)
                        ? value
                        : null
                  })
                }
                aria-label={`时段规则倍率 ${index + 1}`}
              />
            </Col>
            <Col span={8} style={{ marginTop: 8 }}>
              <div className="mf-field-label">适用范围</div>
              <Select
                style={{ width: '100%' }}
                disabled={disabled}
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
      <Button size="small" disabled={disabled} onClick={addRule}>
        添加时段规则
      </Button>
    </div>
  );
}
