-- 0029_fx_usage_items.sql
-- 汇率表 fx_rates、节假日表 holiday_calendar、扣费明细表 usage_request_items（行级汇率/换汇成本、网关上下文/上游错误、性能指标）；
-- usage_requests/usage_attempts 补充汇率、上下文与性能列；tenants 增加分组 group_id。

CREATE TABLE public.fx_rates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    base_currency text NOT NULL CHECK (char_length(base_currency) = 3),
    quote_currency text NOT NULL CHECK (char_length(quote_currency) = 3),
    market_rate numeric(20, 10) NOT NULL CHECK (market_rate > 0),
    markup_bp integer NOT NULL DEFAULT 0 CHECK (markup_bp >= 0 AND markup_bp <= 100000),
    effective_rate numeric(20, 10) NOT NULL CHECK (effective_rate > 0),
    source text NOT NULL DEFAULT 'provider' CHECK (source IN ('provider', 'manual', 'settings-recalc')),
    fetched_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX fx_rates_pair_fetched_idx ON public.fx_rates (base_currency, quote_currency, fetched_at DESC);

CREATE TABLE public.holiday_calendar (
    date date PRIMARY KEY,
    name text NOT NULL,
    timezone text NOT NULL DEFAULT 'Asia/Shanghai',
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE public.usage_request_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    request_id text NOT NULL REFERENCES public.usage_requests(request_id) ON DELETE CASCADE,
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    item_code text NOT NULL REFERENCES public.billing_items(code),
    alias_name text NOT NULL DEFAULT '',
    upstream_model text NOT NULL DEFAULT '',
    provider_id uuid,
    provider_code text NOT NULL DEFAULT '',
    provider_name text NOT NULL DEFAULT '',
    channel_id uuid,
    channel_name text NOT NULL DEFAULT '',
    trace_id text NOT NULL DEFAULT '',
    upstream_request_id text NOT NULL DEFAULT '',
    error_class text,
    http_status integer,
    upstream_error jsonb NOT NULL DEFAULT '{}'::jsonb,
    requested_at timestamptz,
    completed_at timestamptz,
    stream boolean NOT NULL DEFAULT false,
    attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    queue_ms integer NOT NULL DEFAULT 0 CHECK (queue_ms >= 0),
    ttft_ms integer CHECK (ttft_ms IS NULL OR ttft_ms >= 0),
    upstream_ttft_ms integer CHECK (upstream_ttft_ms IS NULL OR upstream_ttft_ms >= 0),
    duration_ms integer NOT NULL DEFAULT 0 CHECK (duration_ms >= 0),
    upstream_duration_ms integer NOT NULL DEFAULT 0 CHECK (upstream_duration_ms >= 0),
    output_tps numeric(12, 2),
    gateway_node text NOT NULL DEFAULT '',
    inflight_at_start integer CHECK (inflight_at_start IS NULL OR inflight_at_start >= 0),
    perf jsonb NOT NULL DEFAULT '{}'::jsonb,
    quantity_micro bigint NOT NULL DEFAULT 0 CHECK (quantity_micro >= 0),
    unit text NOT NULL,
    level_key text NOT NULL DEFAULT 'default',
    unit_price_micro bigint NOT NULL DEFAULT 0 CHECK (unit_price_micro >= 0),
    per_units bigint NOT NULL CHECK (per_units > 0),
    time_rule_key text,
    time_multiplier_bp integer NOT NULL DEFAULT 10000,
    group_multiplier_bp integer NOT NULL DEFAULT 10000,
    pricing_currency text NOT NULL CHECK (char_length(pricing_currency) = 3),
    amount_pricing_micro bigint NOT NULL DEFAULT 0 CHECK (amount_pricing_micro >= 0),
    fx_rate_id uuid REFERENCES public.fx_rates(id),
    fx_market_rate numeric(20, 10) NOT NULL DEFAULT 1,
    fx_effective_rate numeric(20, 10) NOT NULL DEFAULT 1,
    fx_markup_bp integer NOT NULL DEFAULT 0,
    fx_source text NOT NULL DEFAULT '',
    fx_fetched_at timestamptz,
    amount_market_cny_micro bigint NOT NULL DEFAULT 0 CHECK (amount_market_cny_micro >= 0),
    amount_cny_micro bigint NOT NULL DEFAULT 0 CHECK (amount_cny_micro >= 0),
    fx_cost_cny_micro bigint NOT NULL DEFAULT 0 CHECK (fx_cost_cny_micro >= 0),
    cost_amount_pricing_micro bigint NOT NULL DEFAULT 0 CHECK (cost_amount_pricing_micro >= 0),
    cost_fx_rate numeric(20, 10) NOT NULL DEFAULT 1,
    cost_amount_cny_micro bigint NOT NULL DEFAULT 0 CHECK (cost_amount_cny_micro >= 0),
    mapping_miss boolean NOT NULL DEFAULT false,
    snapshot jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX usage_request_items_request_idx ON public.usage_request_items (request_id);
CREATE INDEX usage_request_items_tenant_created_idx ON public.usage_request_items (tenant_id, created_at DESC);
CREATE INDEX usage_request_items_item_idx ON public.usage_request_items (item_code);
CREATE INDEX usage_request_items_trace_idx ON public.usage_request_items (trace_id);
CREATE INDEX usage_request_items_channel_created_idx ON public.usage_request_items (channel_id, created_at DESC);
CREATE INDEX usage_request_items_provider_created_idx ON public.usage_request_items (provider_id, created_at DESC);
CREATE INDEX usage_request_items_node_created_idx ON public.usage_request_items (gateway_node, created_at DESC);
CREATE INDEX usage_request_items_model_created_idx ON public.usage_request_items (alias_name, created_at DESC);
CREATE INDEX usage_request_items_model_channel_created_idx ON public.usage_request_items (alias_name, channel_id, created_at DESC);

ALTER TABLE public.usage_requests
    ADD COLUMN pricing_currency text,
    ADD COLUMN fx_market_rate numeric(20, 10),
    ADD COLUMN fx_effective_rate numeric(20, 10),
    ADD COLUMN fx_markup_bp integer,
    ADD COLUMN fx_source text,
    ADD COLUMN fx_fetched_at timestamptz,
    ADD COLUMN config_revision bigint,
    ADD COLUMN trace_id text NOT NULL DEFAULT '',
    ADD COLUMN upstream_model text NOT NULL DEFAULT '',
    ADD COLUMN provider_id uuid,
    ADD COLUMN provider_code text NOT NULL DEFAULT '',
    ADD COLUMN upstream_request_id text NOT NULL DEFAULT '',
    ADD COLUMN upstream_ttft_ms integer,
    ADD COLUMN queue_ms integer NOT NULL DEFAULT 0,
    ADD COLUMN gateway_node text NOT NULL DEFAULT '',
    ADD COLUMN inflight_at_start integer,
    ADD COLUMN perf jsonb NOT NULL DEFAULT '{}'::jsonb;

CREATE INDEX usage_requests_trace_idx ON public.usage_requests (trace_id);
CREATE INDEX usage_requests_node_created_idx ON public.usage_requests (gateway_node, created_at DESC);

ALTER TABLE public.usage_attempts
    ADD COLUMN upstream_ttft_ms integer,
    ADD COLUMN queue_ms integer NOT NULL DEFAULT 0,
    ADD COLUMN perf jsonb NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE public.tenants
    ADD COLUMN group_id uuid REFERENCES public.groups(id);

CREATE INDEX tenants_group_id_idx ON public.tenants (group_id);

COMMENT ON TABLE public.fx_rates IS '汇率表（append-only）：定价币种 -> CNY 的市场汇率、加价万分比与生效汇率；当前生效 = 每个币种对最新一行';
COMMENT ON COLUMN public.fx_rates.id IS '汇率记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.fx_rates.base_currency IS '基准币种（定价币种），3 位大写字母，如 USD';
COMMENT ON COLUMN public.fx_rates.quote_currency IS '报价币种（结算币种），3 位大写字母，通常为 CNY';
COMMENT ON COLUMN public.fx_rates.market_rate IS '市场汇率（1 基准币种 = N 报价币种），numeric(20,10)，必须大于 0';
COMMENT ON COLUMN public.fx_rates.markup_bp IS '汇率换算成本加价万分比，0~100000（200 = 2%），来源于系统设置快照';
COMMENT ON COLUMN public.fx_rates.effective_rate IS '生效汇率 = market_rate × (1 + markup_bp / 10000)，numeric(20,10)，必须大于 0';
COMMENT ON COLUMN public.fx_rates.source IS '汇率来源枚举：provider 自动抓取、manual 手动覆盖、settings-recalc 系统设置重算';
COMMENT ON COLUMN public.fx_rates.fetched_at IS '汇率获取/生成时间（带时区），默认当前时间；当前生效按此字段倒序取最新';
COMMENT ON COLUMN public.fx_rates.created_at IS '记录写入时间（带时区），默认当前时间；只追加不修改';

COMMENT ON TABLE public.holiday_calendar IS '节假日日历，供分时计价规则按日期判断是否命中节假日；由管理端维护';
COMMENT ON COLUMN public.holiday_calendar.date IS '节假日日期（主键），精确到日';
COMMENT ON COLUMN public.holiday_calendar.name IS '节假日名称，如「元旦」';
COMMENT ON COLUMN public.holiday_calendar.timezone IS '节假日适用时区（IANA 名称），默认 Asia/Shanghai';
COMMENT ON COLUMN public.holiday_calendar.created_at IS '创建时间（带时区），默认当前时间';

COMMENT ON TABLE public.usage_request_items IS '扣费明细（只追加）：每条计量项一行，含档位/倍率/行级汇率与换汇成本、网关上下文/上游错误、性能指标快照';
COMMENT ON COLUMN public.usage_request_items.id IS '扣费明细唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.usage_request_items.request_id IS '所属网关请求标识，外键关联 usage_requests.request_id，请求删除时级联删除';
COMMENT ON COLUMN public.usage_request_items.tenant_id IS '所属租户，外键关联 tenants.id';
COMMENT ON COLUMN public.usage_request_items.item_code IS '计量项编码，外键关联 billing_items.code';
COMMENT ON COLUMN public.usage_request_items.alias_name IS '对外模型别名快照，默认空字符串；不建外键以保留历史';
COMMENT ON COLUMN public.usage_request_items.upstream_model IS '上游模型名快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.provider_id IS '供应商 ID 快照，可空，不建外键以保留历史';
COMMENT ON COLUMN public.usage_request_items.provider_code IS '供应商编码快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.provider_name IS '供应商名称快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.channel_id IS '最终结算渠道 ID 快照，可空，不建外键以保留历史';
COMMENT ON COLUMN public.usage_request_items.channel_name IS '最终结算渠道名称快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.trace_id IS '请求链路追踪标识快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.upstream_request_id IS '上游返回的请求 ID 快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.error_class IS '错误分类快照，成功请求为空';
COMMENT ON COLUMN public.usage_request_items.http_status IS 'HTTP 状态码快照，可空';
COMMENT ON COLUMN public.usage_request_items.upstream_error IS '上游错误详情 JSON，默认空对象；raw_excerpt 截断脱敏';
COMMENT ON COLUMN public.usage_request_items.requested_at IS '请求开始时间（带时区），可空';
COMMENT ON COLUMN public.usage_request_items.completed_at IS '请求结束时间（带时区），可空';
COMMENT ON COLUMN public.usage_request_items.stream IS '是否流式请求，默认 false';
COMMENT ON COLUMN public.usage_request_items.attempt_count IS '上游尝试次数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.queue_ms IS '网关内部排队/准备耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.ttft_ms IS '网关视角首 token/首字节延迟毫秒数，可空且非负';
COMMENT ON COLUMN public.usage_request_items.upstream_ttft_ms IS '上游视角首字节延迟毫秒数，可空且非负';
COMMENT ON COLUMN public.usage_request_items.duration_ms IS '网关总耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.upstream_duration_ms IS '最终 attempt 上游耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.output_tps IS '输出 token 生成速率（token/秒），非流式或无输出为空';
COMMENT ON COLUMN public.usage_request_items.gateway_node IS '网关实例标识快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.inflight_at_start IS '准入时节点在途请求数，可空且非负';
COMMENT ON COLUMN public.usage_request_items.perf IS '扩展性能指标 JSON（chunk_count/retry_count/bytes_in/out 等），默认空对象';
COMMENT ON COLUMN public.usage_request_items.quantity_micro IS '计量数量 ×1e6，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.unit IS '计量单位快照（token/image/second/request 等）';
COMMENT ON COLUMN public.usage_request_items.level_key IS '命中的档位 key，无档位时为 default';
COMMENT ON COLUMN public.usage_request_items.unit_price_micro IS '单价（定价币种 micro / per_units），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.per_units IS '计价单位数量，必须大于 0';
COMMENT ON COLUMN public.usage_request_items.time_rule_key IS '命中的时段规则 key，可空';
COMMENT ON COLUMN public.usage_request_items.time_multiplier_bp IS '时段倍率万分比，默认 10000';
COMMENT ON COLUMN public.usage_request_items.group_multiplier_bp IS '分组倍率万分比，默认 10000';
COMMENT ON COLUMN public.usage_request_items.pricing_currency IS '定价币种，3 位大写字母';
COMMENT ON COLUMN public.usage_request_items.amount_pricing_micro IS '行金额（定价币种 micro），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.fx_rate_id IS '该行使用的汇率记录 ID，CNY 定价或未使用汇率为空';
COMMENT ON COLUMN public.usage_request_items.fx_market_rate IS '该行市场汇率快照，默认 1';
COMMENT ON COLUMN public.usage_request_items.fx_effective_rate IS '该行生效汇率快照，默认 1';
COMMENT ON COLUMN public.usage_request_items.fx_markup_bp IS '该行加价万分比快照，默认 0';
COMMENT ON COLUMN public.usage_request_items.fx_source IS '该行汇率来源快照，默认空字符串';
COMMENT ON COLUMN public.usage_request_items.fx_fetched_at IS '该行汇率获取时间快照，可空';
COMMENT ON COLUMN public.usage_request_items.amount_market_cny_micro IS '按市场汇率折算的行金额（micro-CNY），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.amount_cny_micro IS '按生效汇率折算的实扣行金额（micro-CNY），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.fx_cost_cny_micro IS '行汇率换算成本（micro-CNY）= amount_cny_micro - amount_market_cny_micro，非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.cost_amount_pricing_micro IS '成本行金额（定价币种 micro），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.cost_fx_rate IS '成本行汇率快照，默认 1';
COMMENT ON COLUMN public.usage_request_items.cost_amount_cny_micro IS '成本行折算金额（micro-CNY），非负整数，默认 0';
COMMENT ON COLUMN public.usage_request_items.mapping_miss IS '是否发生映射缺失，默认 false';
COMMENT ON COLUMN public.usage_request_items.snapshot IS '定价快照 JSON（档位/时段/倍率等），默认空对象';
COMMENT ON COLUMN public.usage_request_items.created_at IS '明细创建时间（带时区），默认当前时间；只追加不修改';

COMMENT ON COLUMN public.usage_requests.pricing_currency IS '定价币种快照，3 位大写字母，可空；历史行保持为空';
COMMENT ON COLUMN public.usage_requests.fx_market_rate IS '请求级市场汇率快照，可空';
COMMENT ON COLUMN public.usage_requests.fx_effective_rate IS '请求级生效汇率快照，可空';
COMMENT ON COLUMN public.usage_requests.fx_markup_bp IS '请求级加价万分比快照，可空';
COMMENT ON COLUMN public.usage_requests.fx_source IS '请求级汇率来源快照，可空';
COMMENT ON COLUMN public.usage_requests.fx_fetched_at IS '请求级汇率获取时间快照，可空';
COMMENT ON COLUMN public.usage_requests.config_revision IS '请求使用的配置版本号（config_revisions.id），可空';
COMMENT ON COLUMN public.usage_requests.trace_id IS '请求链路追踪标识，默认空字符串';
COMMENT ON COLUMN public.usage_requests.upstream_model IS '上游模型名快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.provider_id IS '最终结算供应商 ID 快照，可空，不建外键';
COMMENT ON COLUMN public.usage_requests.provider_code IS '最终结算供应商编码快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.upstream_request_id IS '上游返回的请求 ID 快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.upstream_ttft_ms IS '最终 attempt 上游首字节延迟毫秒数，可空且非负';
COMMENT ON COLUMN public.usage_requests.queue_ms IS '网关内部排队/准备耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.gateway_node IS '网关实例标识快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.inflight_at_start IS '准入时节点在途请求数，可空且非负';
COMMENT ON COLUMN public.usage_requests.perf IS '扩展性能指标 JSON，默认空对象';

COMMENT ON COLUMN public.usage_attempts.upstream_ttft_ms IS '本次尝试上游首字节延迟毫秒数，可空且非负';
COMMENT ON COLUMN public.usage_attempts.queue_ms IS '本次尝试排队/准备耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.perf IS '本次尝试扩展性能指标 JSON，默认空对象';

COMMENT ON COLUMN public.tenants.group_id IS '租户绑定的分组，外键关联 groups.id，可空；为空时按默认 1.0 倍计费';

COMMENT ON COLUMN public.system_settings.key IS '设置键，主键；当前白名单：platform_name/portal_registration_enabled/portal_invite_enabled/fx_markup/fx_provider_url/fx_refresh_seconds/fx_stale_seconds/fx_manual_rates';
COMMENT ON COLUMN public.system_settings.value IS '设置值 JSON：platform_name 为字符串，开关为 bool，fx_refresh_seconds/fx_stale_seconds 为整数，fx_markup/fx_manual_rates 为 JSON 对象';
