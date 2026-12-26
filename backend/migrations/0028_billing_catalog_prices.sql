-- 0028_billing_catalog_prices.sql
-- 计量项目录 billing_items（种子 18 项）、用量映射 usage_mappings、价格明细 model_price_items；
-- model_prices 增加 tier_scheme/schedule，回填旧固定列价格到 model_price_items 后删除旧列与 tiers；
-- 扩展 config_revisions 表名白名单与触发器覆盖新配置表。

CREATE TABLE public.billing_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    code text NOT NULL,
    name text NOT NULL,
    unit text NOT NULL CHECK (unit IN ('token', 'image', 'second', 'request', 'page', 'character', 'custom')),
    category text NOT NULL CHECK (category IN ('input', 'output', 'cache', 'media', 'tool', 'fixed')),
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT billing_items_code_unique UNIQUE (code)
);

CREATE UNIQUE INDEX billing_items_code_key ON public.billing_items (lower(code));

INSERT INTO public.billing_items (code, name, unit, category, description) VALUES
    ('text_input', '文本输入', 'token', 'input', '文本输入 token（不含缓存读/写与其他模态）'),
    ('image_input_tokens', '图片输入', 'token', 'input', '多模态图片输入 token'),
    ('audio_input_tokens', '音频输入', 'token', 'input', '多模态音频输入 token'),
    ('video_input_tokens', '视频输入', 'token', 'input', '多模态视频输入 token'),
    ('text_output', '文本输出', 'token', 'output', '文本输出 token'),
    ('image_output_tokens', '图片输出', 'token', 'output', '多模态图片输出 token'),
    ('audio_output_tokens', '音频输出', 'token', 'output', '多模态音频输出 token'),
    ('reasoning_output', '推理输出', 'token', 'output', '推理/思考 token（若上游包含在输出内，映射时相减）'),
    ('cache_read', '缓存读取', 'token', 'cache', '缓存读取 token，不随 TTL 分价'),
    ('cache_write_m', '缓存写入（分钟级）', 'token', 'cache', '缓存写入 token，分钟级 TTL（<1h，如 5m/30m）'),
    ('cache_write_h', '缓存写入（小时级）', 'token', 'cache', '缓存写入 token，小时级 TTL（>=1h，如 1h/12h）'),
    ('image_input_count', '图片输入（按张）', 'image', 'media', '按张计费的输入图片数量'),
    ('image_output_count', '图片输出（按张）', 'image', 'media', '按张计费的输出图片数量'),
    ('audio_input_seconds', '音频输入（按秒）', 'second', 'media', '按秒计费的音频输入时长'),
    ('video_input_seconds', '视频输入（按秒）', 'second', 'media', '按秒计费的视频输入时长'),
    ('video_output_seconds', '视频输出（按秒）', 'second', 'media', '按秒计费的视频输出时长'),
    ('request', '固定请求费', 'request', 'fixed', '每次请求固定费用，替代旧 per_request'),
    ('web_search', '联网搜索', 'request', 'tool', '服务端工具按次计费（如 web_search_requests）')
ON CONFLICT (code) DO NOTHING;

CREATE TABLE public.usage_mappings (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_id uuid REFERENCES public.providers(id),
    alias_id uuid REFERENCES public.model_aliases(id),
    item_code text NOT NULL REFERENCES public.billing_items(code),
    config jsonb NOT NULL DEFAULT '{}'::jsonb,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    updated_by uuid REFERENCES public.admin_users(id),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT usage_mappings_scope_check CHECK (((provider_id IS NOT NULL)::int + (alias_id IS NOT NULL)::int) = 1)
);

CREATE UNIQUE INDEX usage_mappings_provider_key ON public.usage_mappings (provider_id, item_code) WHERE provider_id IS NOT NULL;
CREATE UNIQUE INDEX usage_mappings_alias_key ON public.usage_mappings (alias_id, item_code) WHERE alias_id IS NOT NULL;
CREATE INDEX usage_mappings_item_idx ON public.usage_mappings (item_code);

ALTER TABLE public.model_prices
    ADD COLUMN tier_scheme jsonb NOT NULL DEFAULT '{"levels":[]}'::jsonb,
    ADD COLUMN schedule jsonb NOT NULL DEFAULT '{}'::jsonb;

CREATE TABLE public.model_price_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    price_id uuid NOT NULL REFERENCES public.model_prices(id) ON DELETE CASCADE,
    item_code text NOT NULL REFERENCES public.billing_items(code),
    per_units bigint NOT NULL DEFAULT 1000000 CHECK (per_units > 0),
    prices jsonb NOT NULL DEFAULT '{}'::jsonb,
    cost_prices jsonb NOT NULL DEFAULT '{}'::jsonb,
    cost_mode text NOT NULL DEFAULT 'computed' CHECK (cost_mode IN ('computed', 'mapped')),
    cost_mapping jsonb NOT NULL DEFAULT '{}'::jsonb,
    channel_id uuid REFERENCES public.channels(id),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX model_price_items_price_item_key ON public.model_price_items (price_id, item_code) WHERE channel_id IS NULL;
CREATE UNIQUE INDEX model_price_items_channel_key ON public.model_price_items (price_id, item_code, channel_id) WHERE channel_id IS NOT NULL;
CREATE INDEX model_price_items_item_idx ON public.model_price_items (item_code);

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'text_input', 1000000,
       jsonb_build_object('default', sale_input_per_million),
       jsonb_build_object('default', cost_input_per_million), 'computed'
FROM public.model_prices;

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'text_output', 1000000,
       jsonb_build_object('default', sale_output_per_million),
       jsonb_build_object('default', cost_output_per_million), 'computed'
FROM public.model_prices;

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'cache_read', 1000000,
       jsonb_build_object('default', sale_cached_input_per_million),
       jsonb_build_object('default', cost_cached_input_per_million), 'computed'
FROM public.model_prices;

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'cache_write_m', 1000000,
       jsonb_build_object('default', sale_cache_write_per_million),
       jsonb_build_object('default', cost_cache_write_per_million), 'computed'
FROM public.model_prices;

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'reasoning_output', 1000000,
       jsonb_build_object('default', sale_reasoning_per_million),
       jsonb_build_object('default', cost_reasoning_per_million), 'computed'
FROM public.model_prices;

INSERT INTO public.model_price_items (price_id, item_code, per_units, prices, cost_prices, cost_mode)
SELECT id, 'request', 1,
       jsonb_build_object('default', per_request),
       '{"default": 0}'::jsonb, 'computed'
FROM public.model_prices;

ALTER TABLE public.model_prices
    DROP COLUMN sale_input_per_million,
    DROP COLUMN sale_output_per_million,
    DROP COLUMN sale_cached_input_per_million,
    DROP COLUMN sale_cache_write_per_million,
    DROP COLUMN sale_reasoning_per_million,
    DROP COLUMN cost_input_per_million,
    DROP COLUMN cost_output_per_million,
    DROP COLUMN cost_cached_input_per_million,
    DROP COLUMN cost_cache_write_per_million,
    DROP COLUMN cost_reasoning_per_million,
    DROP COLUMN per_request,
    DROP COLUMN tiers;

ALTER TABLE public.config_revisions
    DROP CONSTRAINT chk_config_revisions_table;

ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups',
        'billing_items', 'usage_mappings', 'model_price_items'));

CREATE TRIGGER trg_billing_items_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.billing_items
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_usage_mappings_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.usage_mappings
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_model_price_items_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.model_price_items
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

COMMENT ON TABLE public.billing_items IS '计费计量项目录，code 全局唯一（小写 snake_case）；被用量映射或价格明细引用时禁止删除';
COMMENT ON COLUMN public.billing_items.id IS '计量项唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.billing_items.code IS '计量项编码，小写 snake_case，全局唯一（按小写比较）；创建后不可修改';
COMMENT ON COLUMN public.billing_items.name IS '计量项展示名称';
COMMENT ON COLUMN public.billing_items.unit IS '计量单位枚举：token、image、second、request、page、character、custom';
COMMENT ON COLUMN public.billing_items.category IS '计量分类枚举：input、output、cache、media、tool、fixed';
COMMENT ON COLUMN public.billing_items.description IS '计量项说明，默认空字符串';
COMMENT ON COLUMN public.billing_items.status IS '状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.billing_items.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.billing_items.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.usage_mappings IS '用量映射：计量项到上游 usage 取值表达式的映射，作用域为 provider 默认或 alias 覆盖（二选一）';
COMMENT ON COLUMN public.usage_mappings.id IS '用量映射唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.usage_mappings.provider_id IS '供应商作用域，外键关联 providers.id；与 alias_id 二选一';
COMMENT ON COLUMN public.usage_mappings.alias_id IS '模型别名作用域，外键关联 model_aliases.id；与 provider_id 二选一，优先级高于 provider 默认';
COMMENT ON COLUMN public.usage_mappings.item_code IS '关联计量项编码，外键关联 billing_items.code';
COMMENT ON COLUMN public.usage_mappings.config IS '映射配置 JSON：简写字符串路径或完整对象 {sources,array,scale_num,scale_den,clamp_min,constant}';
COMMENT ON COLUMN public.usage_mappings.status IS '状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.usage_mappings.updated_by IS '最近更新该映射的管理员 ID，可空，不建外键以保留历史';
COMMENT ON COLUMN public.usage_mappings.updated_at IS '最后更新时间（带时区），默认当前时间；upsert 时刷新';

COMMENT ON TABLE public.model_prices IS '模型价格表，每个模型别名一行；币种为定价币种，金额明细见 model_price_items（整数 micro 定价币种）';
COMMENT ON COLUMN public.model_prices.alias_id IS '所属模型别名，外键关联 model_aliases.id，一个别名仅一行价格';
COMMENT ON COLUMN public.model_prices.currency IS '定价币种，3 位大写字母，如 USD/CNY，默认 USD；结算统一折算 CNY';
COMMENT ON COLUMN public.model_prices.tier_scheme IS '模型级档位方案 JSON：{dimensions?, levels:[{key, when}]}，非空时最后一项必须为无条件默认档 {}';
COMMENT ON COLUMN public.model_prices.schedule IS '模型级时段规则 JSON：{timezone?, holiday_calendar?, rules:[{key?, when?, multiplier_bp, applies_to?}]}，默认空对象';
COMMENT ON COLUMN public.model_prices.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.model_prices.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.model_price_items IS '模型价格明细：模型 × 计量项 × 每 N 单位 × 按档位售价/成本，定价币种 micro 整数';
COMMENT ON COLUMN public.model_price_items.id IS '价格明细唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.model_price_items.price_id IS '所属模型价格，外键关联 model_prices.id，价格删除时级联删除';
COMMENT ON COLUMN public.model_price_items.item_code IS '计量项编码，外键关联 billing_items.code；同一价格下（未指定渠道时）唯一';
COMMENT ON COLUMN public.model_price_items.per_units IS '计价单位数量，默认 1000000（token 类按百万 token），必须大于 0';
COMMENT ON COLUMN public.model_price_items.prices IS '售价 JSON：level_key 或 default -> 定价币种 micro 整数单价（每 per_units）';
COMMENT ON COLUMN public.model_price_items.cost_prices IS '成本价 JSON：level_key 或 default -> 定价币种 micro 整数单价（每 per_units）';
COMMENT ON COLUMN public.model_price_items.cost_mode IS '成本模式枚举：computed 按 cost_prices 计算、mapped 按 cost_mapping 映射，默认 computed';
COMMENT ON COLUMN public.model_price_items.cost_mapping IS 'mapped 成本映射 JSON：{sources, currency}，默认空对象';
COMMENT ON COLUMN public.model_price_items.channel_id IS '预留渠道级成本覆盖，外键关联 channels.id；v1 仅 NULL';
COMMENT ON COLUMN public.model_price_items.status IS '状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.model_price_items.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.model_price_items.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups/billing_items/usage_mappings/model_price_items';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 10 张配置表各写一行 config_revisions，仅保存 id 摘要';
