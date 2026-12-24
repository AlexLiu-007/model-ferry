CREATE TABLE public.model_aliases (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL,
    owned_by text NOT NULL DEFAULT '',
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX model_aliases_name_key ON public.model_aliases (lower(name));
CREATE INDEX model_aliases_status_idx ON public.model_aliases (status);

CREATE TABLE public.route_targets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    alias_id uuid NOT NULL REFERENCES public.model_aliases(id),
    channel_id uuid NOT NULL REFERENCES public.channels(id),
    upstream_model text NOT NULL,
    priority integer NOT NULL DEFAULT 100 CHECK (priority >= 0 AND priority <= 1000),
    weight integer NOT NULL DEFAULT 1 CHECK (weight >= 0 AND weight <= 1000),
    transform text NOT NULL DEFAULT 'passthrough' CHECK (transform IN ('passthrough', 'canonical')),
    capabilities text[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX route_targets_unique_key ON public.route_targets (alias_id, channel_id, lower(upstream_model));
CREATE INDEX route_targets_alias_idx ON public.route_targets (alias_id);
CREATE INDEX route_targets_channel_idx ON public.route_targets (channel_id);

CREATE TABLE public.model_prices (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    alias_id uuid NOT NULL UNIQUE REFERENCES public.model_aliases(id),
    currency text NOT NULL DEFAULT 'USD' CHECK (char_length(currency) = 3),
    sale_input_per_million bigint NOT NULL DEFAULT 0 CHECK (sale_input_per_million >= 0),
    sale_output_per_million bigint NOT NULL DEFAULT 0 CHECK (sale_output_per_million >= 0),
    sale_cached_input_per_million bigint NOT NULL DEFAULT 0 CHECK (sale_cached_input_per_million >= 0),
    sale_cache_write_per_million bigint NOT NULL DEFAULT 0 CHECK (sale_cache_write_per_million >= 0),
    sale_reasoning_per_million bigint NOT NULL DEFAULT 0 CHECK (sale_reasoning_per_million >= 0),
    cost_input_per_million bigint NOT NULL DEFAULT 0 CHECK (cost_input_per_million >= 0),
    cost_output_per_million bigint NOT NULL DEFAULT 0 CHECK (cost_output_per_million >= 0),
    cost_cached_input_per_million bigint NOT NULL DEFAULT 0 CHECK (cost_cached_input_per_million >= 0),
    cost_cache_write_per_million bigint NOT NULL DEFAULT 0 CHECK (cost_cache_write_per_million >= 0),
    cost_reasoning_per_million bigint NOT NULL DEFAULT 0 CHECK (cost_reasoning_per_million >= 0),
    per_request bigint NOT NULL DEFAULT 0 CHECK (per_request >= 0),
    tiers jsonb NOT NULL DEFAULT '[]'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX model_prices_currency_idx ON public.model_prices (currency);

CREATE TABLE public.groups (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL,
    multiplier_bp integer NOT NULL DEFAULT 10000 CHECK (multiplier_bp >= 1 AND multiplier_bp <= 100000),
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX groups_name_key ON public.groups (lower(name));
CREATE INDEX groups_status_idx ON public.groups (status);

COMMENT ON TABLE public.model_aliases IS '对外模型别名，运营维护；被路由目标或价格引用时禁止删除';
COMMENT ON COLUMN public.model_aliases.id IS '模型别名唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.model_aliases.name IS '对外模型名，1~128 个字符，仅字母、数字与 . _ : / -；按小写形式全局唯一';
COMMENT ON COLUMN public.model_aliases.owned_by IS '模型归属方展示名，最多 64 个字符，默认空字符串';
COMMENT ON COLUMN public.model_aliases.description IS '描述，最多 500 个字符，默认空字符串';
COMMENT ON COLUMN public.model_aliases.status IS '模型别名状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.model_aliases.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.model_aliases.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.route_targets IS '模型别名的路由目标，保存渠道、上游模型名与优先级/权重/变换/能力覆盖；网关按 priority 升序选择';
COMMENT ON COLUMN public.route_targets.id IS '路由目标唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.route_targets.alias_id IS '所属模型别名，外键关联 model_aliases.id';
COMMENT ON COLUMN public.route_targets.channel_id IS '目标渠道，外键关联 channels.id';
COMMENT ON COLUMN public.route_targets.upstream_model IS '上游模型名，1~128 个字符，仅字母、数字与 . _ : / -；同一别名+渠道下按小写形式唯一';
COMMENT ON COLUMN public.route_targets.priority IS '优先级，整数 0~1000，默认 100；数值越小优先级越高';
COMMENT ON COLUMN public.route_targets.weight IS '同优先级内的加权权重，整数 0~1000，默认 1';
COMMENT ON COLUMN public.route_targets.transform IS '请求/响应变换方式枚举：passthrough 透传、canonical 归一，默认 passthrough';
COMMENT ON COLUMN public.route_targets.capabilities IS '能力覆盖列表，字符串数组，最多 20 项（去重后），默认空数组';
COMMENT ON COLUMN public.route_targets.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.route_targets.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.model_prices IS '模型价格，每个模型别名一行；金额均为整数微货币单位（1e-6 货币），按百万 token 计价';
COMMENT ON COLUMN public.model_prices.id IS '模型价格唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.model_prices.alias_id IS '所属模型别名，外键关联 model_aliases.id，一个别名仅一行价格';
COMMENT ON COLUMN public.model_prices.currency IS '计价币种，3 位大写字母，如 USD，默认 USD';
COMMENT ON COLUMN public.model_prices.sale_input_per_million IS '对客售价-输入，整数微货币单位/百万 token，默认 0';
COMMENT ON COLUMN public.model_prices.sale_output_per_million IS '对客售价-输出，整数微货币单位/百万 token，默认 0';
COMMENT ON COLUMN public.model_prices.sale_cached_input_per_million IS '对客售价-缓存输入，整数微货币单位/百万 token，默认 0';
COMMENT ON COLUMN public.model_prices.sale_cache_write_per_million IS '对客售价-缓存写入，整数微货币单位/百万 token，默认 0';
COMMENT ON COLUMN public.model_prices.sale_reasoning_per_million IS '对客售价-推理，整数微货币单位/百万 token，默认 0';
COMMENT ON COLUMN public.model_prices.cost_input_per_million IS '上游成本-输入，整数微货币单位/百万 token，默认 0；仅用于毛利与报表';
COMMENT ON COLUMN public.model_prices.cost_output_per_million IS '上游成本-输出，整数微货币单位/百万 token，默认 0；仅用于毛利与报表';
COMMENT ON COLUMN public.model_prices.cost_cached_input_per_million IS '上游成本-缓存输入，整数微货币单位/百万 token，默认 0；仅用于毛利与报表';
COMMENT ON COLUMN public.model_prices.cost_cache_write_per_million IS '上游成本-缓存写入，整数微货币单位/百万 token，默认 0；仅用于毛利与报表';
COMMENT ON COLUMN public.model_prices.cost_reasoning_per_million IS '上游成本-推理，整数微货币单位/百万 token，默认 0；仅用于毛利与报表';
COMMENT ON COLUMN public.model_prices.per_request IS '每次请求固定费，整数微货币单位/次，默认 0';
COMMENT ON COLUMN public.model_prices.tiers IS '按上下文长度分档的价格结构，JSON 数组（最多 10 项，项为对象且值为 string/number/bool），默认空数组；MVP 仅存储与校验结构';
COMMENT ON COLUMN public.model_prices.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.model_prices.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.groups IS '分组与倍率，供后续租户/令牌绑定与计费使用；本版本无引用守卫';
COMMENT ON COLUMN public.groups.id IS '分组唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.groups.name IS '分组名称，1~64 个字符，按小写形式全局唯一';
COMMENT ON COLUMN public.groups.multiplier_bp IS '倍率万分比整数，10000 = 1.0 倍，范围 1~100000，默认 10000';
COMMENT ON COLUMN public.groups.description IS '描述，最多 500 个字符，默认空字符串';
COMMENT ON COLUMN public.groups.status IS '分组状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.groups.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.groups.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';
