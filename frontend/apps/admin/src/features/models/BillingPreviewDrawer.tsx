import { useMutation, useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  Checkbox,
  Descriptions,
  Drawer,
  Input,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  type TableProps
} from 'antd';
import { useState } from 'react';
import {
  previewBilling,
  type BillingChargeFlags,
  type BillingChargeLine,
  type BillingPreviewResponse,
  type PreviewBillingInput
} from '../../api/billing';
import { listModelVersions } from '../../api/modelVersions';
import type { ModelPriceSummary } from '../../api/prices';
import { describeApiError } from '../../app/feedback';
import { formatMicroCnyExact } from '../../utils/money';
import {
  mappingProtocolCode,
  PROTOCOL_OPTIONS,
  protocolLabel
} from '../../utils/protocols';

interface BillingPreviewDrawerProps {
  record: ModelPriceSummary;
  versionId?: string;
  onClose: () => void;
}

const STANDARD_USAGE_TEMPLATES: Record<string, Record<string, unknown>> = {
  openai_chat: {
    prompt_tokens: 1000,
    completion_tokens: 500
  },
  openai_responses: {
    input_tokens: 1000,
    output_tokens: 500,
    input_tokens_details: {
      cached_tokens: 100,
      cache_write_tokens: 200,
      cache_write_tokens_details: {
        ttl_30m_tokens: 150,
        ttl_12h_tokens: 50
      }
    },
    output_tokens_details: {
      reasoning_tokens: 100
    }
  },
  anthropic_messages: {
    input_tokens: 1000,
    output_tokens: 500,
    cache_read_input_tokens: 100,
    cache_creation: {
      ephemeral_5m_input_tokens: 150,
      ephemeral_1h_input_tokens: 50
    },
    output_tokens_details: {
      thinking_tokens: 100
    }
  },
  gemini_generate_content: {
    promptTokenCount: 1000,
    cachedContentTokenCount: 100,
    candidatesTokenCount: 500,
    thoughtsTokenCount: 100
  },
  bedrock_converse: {
    inputTokens: 1000,
    outputTokens: 500,
    cacheReadInputTokens: 100,
    cacheWriteInputTokens: 200,
    cacheDetails: [
      { ttl: '5m', inputTokens: 150 },
      { ttl: '1h', inputTokens: 50 }
    ]
  },
  openai_images: {
    input_tokens: 1000,
    input_tokens_details: {
      image_tokens: 200
    },
    output_tokens: 500
  },
  openai_audio: {
    input_token_details: {
      text_tokens: 900,
      audio_tokens: 100
    },
    output_tokens: 500,
    output_token_details: {
      audio_tokens: 100
    },
    seconds: 10
  }
};

const usageTemplateFor = (protocol: string | undefined): string => {
  const standard = protocol ? mappingProtocolCode(protocol) : undefined;
  return JSON.stringify(
    (standard && STANDARD_USAGE_TEMPLATES[standard]) ||
      STANDARD_USAGE_TEMPLATES.openai_chat,
    null,
    2
  );
};

const USAGE_TEMPLATE = usageTemplateFor('openai_chat');

const FLAG_LABELS: Record<string, string> = {
  estimated: 'estimated（预估）',
  incomplete: 'incomplete（不完整）',
  mapping_miss: 'mapping_miss（映射缺失）'
};

const formatQtyMicro = (qtyMicro: number): string => {
  if (!Number.isFinite(qtyMicro)) {
    return '--';
  }
  const negative = qtyMicro < 0;
  const absolute = Math.abs(Math.trunc(qtyMicro));
  const whole = Math.floor(absolute / 1_000_000);
  const fraction = String(absolute % 1_000_000)
    .padStart(6, '0')
    .replace(/0+$/, '');
  return `${negative ? '-' : ''}${whole}${fraction ? `.${fraction}` : ''}`;
};

const formatRate = (value: number | string | null | undefined): string => {
  if (value === null || value === undefined || value === '') {
    return '--';
  }
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      return '--';
    }
    return String(Number(value.toFixed(10)));
  }
  const text = String(value).trim();
  if (!/^-?\d+(\.\d+)?$/.test(text)) {
    return text || '--';
  }
  return text.includes('.')
    ? text.replace(/0+$/, '').replace(/\.$/, '')
    : text;
};

const normalizeFlags = (flags: BillingChargeFlags | undefined): string[] => {
  if (!flags) {
    return [];
  }
  if (Array.isArray(flags)) {
    return flags.filter((flag): flag is string => typeof flag === 'string');
  }
  return Object.entries(flags)
    .filter(([, enabled]) => enabled === true)
    .map(([key]) => key);
};

const parseJsonObject = (
  text: string,
  label: string
): { ok: true; value: Record<string, unknown> } | { ok: false; message: string } => {
  const trimmed = text.trim();
  if (!trimmed) {
    return { ok: false, message: `${label} JSON 不能为空` };
  }
  try {
    const parsed: unknown = JSON.parse(trimmed);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      return { ok: false, message: `${label} 需为 JSON 对象` };
    }
    return { ok: true, value: parsed as Record<string, unknown> };
  } catch {
    return { ok: false, message: `${label} JSON 格式不正确` };
  }
};

export function BillingPreviewDrawer({
  record,
  versionId,
  onClose
}: BillingPreviewDrawerProps) {
  const [selectedVersionId, setSelectedVersionId] = useState<string | null>(
    null
  );
  const [usageText, setUsageText] = useState(USAGE_TEMPLATE);
  const [usageDirty, setUsageDirty] = useState(false);
  const [requestText, setRequestText] = useState('');
  const [responseText, setResponseText] = useState('');
  const [protocol, setProtocol] = useState<string | undefined>(undefined);
  const [requestedAt, setRequestedAt] = useState('');
  const [fxEnabled, setFxEnabled] = useState(false);
  const [fxCurrency, setFxCurrency] = useState(record.currency || 'USD');
  const [fxMarketRate, setFxMarketRate] = useState('');
  const [fxMarkupBp, setFxMarkupBp] = useState('');
  const [formError, setFormError] = useState<string | null>(null);

  const previewMutation = useMutation({
    mutationFn: (input: PreviewBillingInput) => previewBilling(input)
  });

  const versionsQuery = useQuery({
    queryKey: ['model-versions', record.alias_id],
    queryFn: () => listModelVersions(record.alias_id)
  });
  const versions = versionsQuery.data?.items ?? [];
  const activeVersion =
    versions.find((version) => version.status === 'active') ?? null;
  const effectiveVersionId =
    selectedVersionId ??
    versionId ??
    record.version_id ??
    activeVersion?.id ??
    undefined;
  const versionOptions = versions.map((version) => ({
    label: `${version.version}（${version.status === 'active' ? '生效' : '停用'}）`,
    value: version.id
  }));
  if (
    effectiveVersionId &&
    !versionOptions.some((option) => option.value === effectiveVersionId) &&
    record.version_id === effectiveVersionId &&
    record.version
  ) {
    versionOptions.unshift({
      label: `${record.version}（${record.is_active_version ? '生效' : '停用'}）`,
      value: effectiveVersionId
    });
  }

  const handleProtocolChange = (value?: string) => {
    setProtocol(value);
    if (!usageDirty) {
      setUsageText(usageTemplateFor(value));
    }
  };

  const handleResetUsageTemplate = () => {
    setUsageText(usageTemplateFor(protocol));
    setUsageDirty(false);
  };

  const handlePreview = async () => {
    setFormError(null);

    const usage = parseJsonObject(usageText, 'usage');
    if (!usage.ok) {
      setFormError(usage.message);
      return;
    }

    const body: PreviewBillingInput = {
      alias_id: record.alias_id,
      usage: usage.value
    };
    if (effectiveVersionId) {
      body.version_id = effectiveVersionId;
    }

    const requestTextTrimmed = requestText.trim();
    if (requestTextTrimmed) {
      const request = parseJsonObject(requestText, 'request');
      if (!request.ok) {
        setFormError(request.message);
        return;
      }
      body.request = request.value;
    }

    const responseTextTrimmed = responseText.trim();
    if (responseTextTrimmed) {
      const response = parseJsonObject(responseText, 'response');
      if (!response.ok) {
        setFormError(response.message);
        return;
      }
      body.response = response.value;
    }

    if (protocol) {
      body.protocol = protocol;
    }

    const requestedAtTrimmed = requestedAt.trim();
    if (requestedAtTrimmed) {
      if (Number.isNaN(Date.parse(requestedAtTrimmed))) {
        setFormError('requested_at 需为合法的 RFC3339 时间');
        return;
      }
      body.requested_at = requestedAtTrimmed;
    }

    if (fxEnabled) {
      const currency = fxCurrency.trim().toUpperCase();
      const marketRate = Number(fxMarketRate);
      const markupTrimmed = fxMarkupBp.trim();
      if (!/^[A-Za-z]{3}$/.test(currency)) {
        setFormError('fx_override.currency 需为 3 位币种代码');
        return;
      }
      if (!fxMarketRate.trim() || !Number.isFinite(marketRate) || marketRate <= 0) {
        setFormError('fx_override.market_rate 需为大于 0 的数字');
        return;
      }
      let markupBp: number | undefined;
      if (markupTrimmed) {
        markupBp = Number(markupTrimmed);
        if (
          !Number.isFinite(markupBp) ||
          !Number.isInteger(markupBp) ||
          markupBp < 0
        ) {
          setFormError('fx_override.markup_bp 需为非负整数');
          return;
        }
      }
      body.fx_override = {
        currency,
        market_rate: marketRate,
        ...(markupBp === undefined ? {} : { markup_bp: markupBp })
      };
    }

    try {
      await previewMutation.mutateAsync(body);
    } catch {
      // 错误通过 previewMutation.error 在抽屉内展示
    }
  };

  const preview: BillingPreviewResponse | undefined = previewMutation.data;
  const charge = preview?.charge;
  const lines = charge?.lines ?? [];
  const flags = normalizeFlags(charge?.flags);
  const pricingCurrency = charge?.pricing_currency ?? record.currency ?? '--';
  const firstLine = lines[0];
  const fxMarket = charge?.fx?.market_rate ?? firstLine?.fx_market_rate;
  const fxEffective = charge?.fx?.effective_rate ?? firstLine?.fx_effective_rate;
  const fxMarkup = charge?.fx?.markup_bp ?? firstLine?.fx_markup_bp;
  const totalMarketCny = lines.reduce(
    (sum, line) => sum + (line.amount_market_cny_micro ?? 0),
    0
  );
  const levelKey =
    preview?.level_key ?? charge?.level_key ?? firstLine?.level_key ?? '--';
  const scheduleRuleKey =
    preview?.schedule_rule_key ?? charge?.schedule_rule_key ?? '--';
  const mappingMisses = preview?.mapping_misses ?? [];
  const warnings = preview?.warnings ?? [];
  const previewError = previewMutation.isError
    ? describeApiError(previewMutation.error, '计费试算失败')
    : null;

  const columns: TableProps<BillingChargeLine>['columns'] = [
    { title: '计量项', dataIndex: 'item_code', key: 'item_code' },
    { title: '单位', dataIndex: 'unit', key: 'unit' },
    {
      title: '数量',
      dataIndex: 'qty_micro',
      key: 'qty_micro',
      render: (value: number) => (
        <span title={`qty_micro: ${value}`}>{formatQtyMicro(value)}</span>
      )
    },
    { title: '档位', dataIndex: 'level_key', key: 'level_key' },
    {
      title: '单价（micro / per_units）',
      key: 'unit_price',
      render: (_, line) => (
        <span title={`unit_price_micro: ${line.unit_price_micro}`}>
          {line.unit_price_micro} / {line.per_units}
        </span>
      )
    },
    {
      title: '定价币种金额',
      key: 'amount_pricing',
      render: (_, line) => (
        <span title={`amount_pricing_micro: ${line.amount_pricing_micro}`}>
          {formatMicroCnyExact(line.amount_pricing_micro)}
        </span>
      )
    },
    {
      title: '市场折算 CNY',
      dataIndex: 'amount_market_cny_micro',
      key: 'amount_market_cny_micro',
      render: (value: number) => formatMicroCnyExact(value)
    },
    {
      title: '实扣 CNY',
      dataIndex: 'amount_cny_micro',
      key: 'amount_cny_micro',
      render: (value: number) => formatMicroCnyExact(value)
    },
    {
      title: '换汇成本 CNY',
      dataIndex: 'fx_cost_cny_micro',
      key: 'fx_cost_cny_micro',
      render: (value: number) => formatMicroCnyExact(value)
    },
    {
      title: '成本 CNY',
      dataIndex: 'cost_amount_cny_micro',
      key: 'cost_amount_cny_micro',
      render: (value: number) => formatMicroCnyExact(value)
    },
    {
      title: 'mapping_miss',
      dataIndex: 'mapping_miss',
      key: 'mapping_miss',
      render: (value: boolean) =>
        value ? <Tag color="red">是</Tag> : <Tag>否</Tag>
    }
  ];

  return (
    <Drawer
      open
      title={`计费试算 · ${record.alias_name}`}
      width={1120}
      onClose={onClose}
      destroyOnHidden
    >
      <Space direction="vertical" size="middle" style={{ width: '100%' }}>
        <div>
          <Typography.Text strong>模型别名</Typography.Text>
          <Input
            disabled
            aria-label="试算模型别名"
            value={`${record.alias_name}（${record.alias_id}）`}
          />
        </div>

        <div>
          <Typography.Text strong>版本</Typography.Text>
          <Select
            style={{ width: 260, display: 'block' }}
            aria-label="试算版本"
            loading={versionsQuery.isLoading}
            value={effectiveVersionId}
            options={versionOptions}
            onChange={(value: string) => setSelectedVersionId(value)}
          />
        </div>

        <div>
          <Space align="center">
            <Typography.Text strong>usage JSON（必填）</Typography.Text>
            <Button size="small" type="link" onClick={handleResetUsageTemplate}>
              填入示例
            </Button>
          </Space>
          <Input.TextArea
            rows={6}
            aria-label="usage JSON"
            value={usageText}
            onChange={(event) => {
              setUsageText(event.target.value);
              setUsageDirty(true);
            }}
          />
        </div>

        <div>
          <Typography.Text strong>request JSON（可选）</Typography.Text>
          <Input.TextArea
            rows={2}
            aria-label="request JSON"
            placeholder='{"stream": false}'
            value={requestText}
            onChange={(event) => setRequestText(event.target.value)}
          />
        </div>

        <div>
          <Typography.Text strong>response JSON（可选）</Typography.Text>
          <Input.TextArea
            rows={2}
            aria-label="response JSON"
            placeholder='{"width": 1024, "height": 1024}'
            value={responseText}
            onChange={(event) => setResponseText(event.target.value)}
          />
        </div>

        <Space wrap size="middle" align="start">
          <div style={{ minWidth: 240 }}>
            <Typography.Text strong>协议（可选）</Typography.Text>
            <Select
              allowClear
              showSearch
              optionFilterProp="label"
              style={{ width: 260, display: 'block' }}
              aria-label="试算协议"
              placeholder="默认按别名首条路由协议或 openai_chat"
              value={protocol}
              onChange={handleProtocolChange}
              options={PROTOCOL_OPTIONS}
            />
          </div>
          <div style={{ minWidth: 300 }}>
            <Typography.Text strong>requested_at（可选，RFC3339）</Typography.Text>
            <Input
              aria-label="requested_at"
              placeholder="2026-12-26T10:00:00+08:00"
              value={requestedAt}
              onChange={(event) => setRequestedAt(event.target.value)}
            />
          </div>
        </Space>

        <div>
          <Checkbox
            checked={fxEnabled}
            onChange={(event) => setFxEnabled(event.target.checked)}
          >
            使用 fx_override 覆盖汇率
          </Checkbox>
          {fxEnabled && (
            <Space wrap size="middle" style={{ marginTop: 8 }}>
              <Input
                style={{ width: 120 }}
                aria-label="fx_override 币种"
                placeholder="USD"
                value={fxCurrency}
                onChange={(event) => setFxCurrency(event.target.value)}
              />
              <Input
                style={{ width: 160 }}
                aria-label="fx_override 市场汇率"
                placeholder="7.1"
                value={fxMarketRate}
                onChange={(event) => setFxMarketRate(event.target.value)}
              />
              <Input
                style={{ width: 160 }}
                aria-label="fx_override 加价 bp"
                placeholder="200"
                value={fxMarkupBp}
                onChange={(event) => setFxMarkupBp(event.target.value)}
              />
            </Space>
          )}
        </div>

        <Space>
          <Button
            type="primary"
            loading={previewMutation.isPending}
            onClick={() => void handlePreview()}
          >
            开始试算
          </Button>
        </Space>

        {formError && (
          <Alert type="error" showIcon message={formError} />
        )}

        {previewError && (
          <Alert
            type="error"
            showIcon
            message={previewError.message}
            description={previewError.description}
          />
        )}

        {charge && (
          <>
            {mappingMisses.length > 0 && (
              <Alert
                type="warning"
                showIcon
                message="映射缺失（mapping_misses）"
                description={mappingMisses
                  .map((item) =>
                    typeof item === 'string' ? item : JSON.stringify(item)
                  )
                  .join('；')}
              />
            )}
            {warnings.length > 0 && (
              <Alert
                type="warning"
                showIcon
                message="提示（warnings）"
                description={warnings
                  .map((item) =>
                    typeof item === 'string' ? item : JSON.stringify(item)
                  )
                  .join('；')}
              />
            )}

            <Descriptions
              title="合计"
              bordered
              size="small"
              column={2}
              items={[
                {
                  key: 'pricing_total',
                  label: '定价币种总额',
                  children: (
                    <span
                      title={`total_pricing_micro: ${charge.total_pricing_micro}`}
                    >
                      {pricingCurrency}{' '}
                      {formatMicroCnyExact(charge.total_pricing_micro)}
                    </span>
                  )
                },
                {
                  key: 'market_total',
                  label: '市场折算 CNY',
                  children: formatMicroCnyExact(totalMarketCny)
                },
                {
                  key: 'charge_cny',
                  label: '实扣 CNY',
                  children: formatMicroCnyExact(charge.charge_cny_micro)
                },
                {
                  key: 'cost_cny',
                  label: '成本 CNY',
                  children: formatMicroCnyExact(charge.cost_cny_micro)
                },
                {
                  key: 'margin_cny',
                  label: '毛利 CNY',
                  children: formatMicroCnyExact(charge.margin_cny_micro)
                },
                {
                  key: 'fx',
                  label: '汇率',
                  children: `市场 ${formatRate(fxMarket)} · 有效 ${formatRate(
                    fxEffective
                  )} · 加价 ${fxMarkup ?? '--'} bp`
                },
                {
                  key: 'version',
                  label: '版本',
                  children: preview?.version ?? '--'
                },
                {
                  key: 'protocol',
                  label: '协议',
                  children: preview?.protocol
                    ? `${protocolLabel(preview.protocol)}（${preview.protocol}）`
                    : '--'
                },
                {
                  key: 'level_key',
                  label: '档位',
                  children: levelKey
                },
                {
                  key: 'schedule_rule_key',
                  label: '时段规则',
                  children: scheduleRuleKey || '--'
                },
                {
                  key: 'flags',
                  label: 'flags',
                  children:
                    flags.length > 0 ? (
                      <Space size={[4, 4]} wrap>
                        {flags.map((flag) => (
                          <Tag key={flag} color="orange">
                            {FLAG_LABELS[flag] ?? flag}
                          </Tag>
                        ))}
                      </Space>
                    ) : (
                      '无'
                    )
                }
              ]}
            />

            <Table<BillingChargeLine>
              rowKey={(line) =>
                `${line.item_code}-${line.unit}-${line.level_key}`
              }
              size="small"
              columns={columns}
              dataSource={lines}
              pagination={false}
              scroll={{ x: 1180 }}
              locale={{ emptyText: '无计费明细' }}
            />
          </>
        )}
      </Space>
    </Drawer>
  );
}
