import {
  Alert,
  Button,
  Col,
  Input,
  Modal,
  Row,
  Space,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import type { BillingSchedule } from '../../api/billingSchedules';
import type { PriceScheduleRule } from '../../api/prices';
import {
  ScheduleRulesEditor,
  buildScheduleRules,
  parseRuleDrafts,
  type RuleDraft
} from './ScheduleRulesEditor';

export interface ScheduleFormValues {
  name: string;
  description: string;
  timezone: string;
  holiday_calendar: string;
  rules: PriceScheduleRule[];
}

interface ScheduleFormModalProps {
  open: boolean;
  record: BillingSchedule | null;
  submitting: boolean;
  disabled?: boolean;
  onCancel: () => void;
  onSubmit: (values: ScheduleFormValues) => Promise<void>;
}

const DEFAULT_TIMEZONE = 'Asia/Shanghai';
const PRESET_FILLED_NOTICE = '已填充预设规则，请填写规则名称';
const HOLIDAY_HINT = '节假日暂不单独处理，周末/其他时段为空闲';
const TIMEZONE_PATTERN = /^[A-Za-z][A-Za-z0-9_+-]*(?:\/[A-Za-z0-9_+-]+)*$/;

const deepSeekRule = (
  key: string,
  days: string,
  time: string,
  multiplierBp: number
): RuleDraft => ({
  key,
  days,
  daysIsArray: false,
  time,
  timeIsArray: time ? true : false,
  holiday: '',
  multiplier_bp: multiplierBp,
  applies_to: 'both'
});

export function ScheduleFormModal({
  open,
  record,
  submitting,
  disabled = false,
  onCancel,
  onSubmit
}: ScheduleFormModalProps) {
  const isEdit = record !== null;
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [timezone, setTimezone] = useState(DEFAULT_TIMEZONE);
  const [holidayCalendar, setHolidayCalendar] = useState('');
  const [rules, setRules] = useState<RuleDraft[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [presetNotice, setPresetNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    setName(record?.name ?? '');
    setDescription(record?.description ?? '');
    setTimezone(record?.timezone ?? DEFAULT_TIMEZONE);
    setHolidayCalendar(record?.holiday_calendar ?? '');
    setRules(parseRuleDrafts(record?.rules));
    setError(null);
    setPresetNotice(null);
  }, [open, record]);

  const applyDeepSeekPreset = () => {
    setTimezone(DEFAULT_TIMEZONE);
    setHolidayCalendar('');
    setRules([
      deepSeekRule('peak-am', 'mon-fri', '09:00-12:00', 10000),
      deepSeekRule('peak-pm', 'mon-fri', '14:00-18:00', 10000),
      {
        key: 'off-peak',
        days: '',
        daysIsArray: false,
        time: '',
        timeIsArray: false,
        holiday: '',
        multiplier_bp: 5000,
        applies_to: 'both'
      }
    ]);
    setPresetNotice(name.trim() ? null : PRESET_FILLED_NOTICE);
  };

  const handleSubmit = () => {
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError('请输入时段规则名称');
      return;
    }
    if (trimmedName.length > 64) {
      setError('时段规则名称不能超过 64 个字符');
      return;
    }
    const trimmedTimezone = timezone.trim();
    if (!trimmedTimezone || trimmedTimezone.length > 64) {
      setError('时区不能为空且不超过 64 个字符');
      return;
    }
    if (!TIMEZONE_PATTERN.test(trimmedTimezone)) {
      setError('时区格式不正确（如 Asia/Shanghai）');
      return;
    }
    const trimmedHoliday = holidayCalendar.trim();
    if (trimmedHoliday.length > 32) {
      setError('节假日日历不能超过 32 个字符');
      return;
    }
    const builtRules = buildScheduleRules(rules, { requireAtLeastOne: true });
    if (typeof builtRules === 'string') {
      setError(builtRules);
      return;
    }
    setError(null);
    void onSubmit({
      name: trimmedName,
      description: description.trim(),
      timezone: trimmedTimezone,
      holiday_calendar: trimmedHoliday,
      rules: builtRules
    });
  };

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑时段规则' : '新建时段规则'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      okButtonProps={{ disabled }}
      onOk={handleSubmit}
      onCancel={onCancel}
      width={880}
      destroyOnHidden
      styles={{ body: { maxHeight: '65vh', overflowY: 'auto' } }}
    >
      {presetNotice && (
        <Alert
          type="info"
          showIcon
          message={presetNotice}
          style={{ marginBottom: 12 }}
        />
      )}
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
          <div className="mf-field-label">名称</div>
          <Input
            maxLength={64}
            showCount
            value={name}
            disabled={disabled}
            onChange={(event) => {
              setName(event.target.value);
              if (event.target.value.trim()) {
                setPresetNotice(null);
              }
            }}
            autoComplete="off"
            aria-label="时段规则名称"
            placeholder="如 DeepSeek 分时（工作日高峰）"
          />
        </Col>
        <Col span={12}>
          <div className="mf-field-label">描述</div>
          <Input
            value={description}
            disabled={disabled}
            onChange={(event) => setDescription(event.target.value)}
            autoComplete="off"
            aria-label="时段规则描述"
            placeholder="可选"
          />
        </Col>
      </Row>
      <Row gutter={12} style={{ marginTop: 12 }}>
        <Col span={12}>
          <div className="mf-field-label">时区</div>
          <Input
            value={timezone}
            disabled={disabled}
            onChange={(event) => setTimezone(event.target.value)}
            autoComplete="off"
            aria-label="时段规则时区"
            placeholder={DEFAULT_TIMEZONE}
          />
        </Col>
        <Col span={12}>
          <div className="mf-field-label">节假日日历</div>
          <Input
            value={holidayCalendar}
            disabled={disabled}
            onChange={(event) => setHolidayCalendar(event.target.value)}
            autoComplete="off"
            aria-label="时段规则节假日日历"
            placeholder="可选，默认留空"
          />
        </Col>
      </Row>
      <Space
        style={{
          width: '100%',
          marginTop: 16,
          marginBottom: 8,
          justifyContent: 'space-between'
        }}
        wrap
      >
        <Button
          size="small"
          disabled={disabled}
          onClick={applyDeepSeekPreset}
        >
          DeepSeek 分时预设
        </Button>
        <Typography.Text type="secondary">{HOLIDAY_HINT}</Typography.Text>
      </Space>
      <ScheduleRulesEditor
        rules={rules}
        disabled={disabled}
        onChange={setRules}
      />
    </Modal>
  );
}
