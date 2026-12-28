-- 0045_discount_system.sql
-- 折扣体系：
-- 1. model_aliases.discount_bp 模型默认折扣；
-- 2. channels.cost_discount_bp 渠道采购成本折扣；
-- 3. tenant_discounts 租户专属折扣规则（租户+模型，可选渠道/上游 Key）；
-- 4. usage_request_items 新增折扣与上游 Key 快照列；
-- 5. 扩展 config_revisions 白名单与触发器。
-- 迁移可重复执行（幂等）：ADD COLUMN IF NOT EXISTS / CREATE TABLE IF NOT EXISTS /
-- DROP CONSTRAINT IF EXISTS + ADD / CREATE INDEX IF NOT EXISTS。

ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS discount_bp integer NOT NULL DEFAULT 10000;
ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_discount_bp_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_discount_bp_check
    CHECK (discount_bp >= 1 AND discount_bp <= 100000);

ALTER TABLE public.channels
    ADD COLUMN IF NOT EXISTS cost_discount_bp integer NOT NULL DEFAULT 10000;
ALTER TABLE public.channels
    DROP CONSTRAINT IF EXISTS channels_cost_discount_bp_check;
ALTER TABLE public.channels
    ADD CONSTRAINT channels_cost_discount_bp_check
    CHECK (cost_discount_bp >= 1 AND cost_discount_bp <= 100000);

CREATE TABLE IF NOT EXISTS public.tenant_discounts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id) ON DELETE CASCADE,
    alias_id uuid NOT NULL REFERENCES public.model_aliases(id) ON DELETE CASCADE,
    channel_id uuid REFERENCES public.channels(id) ON DELETE CASCADE,
    channel_key_id uuid REFERENCES public.channel_keys(id) ON DELETE CASCADE,
    discount_bp integer NOT NULL CHECK (discount_bp >= 1 AND discount_bp <= 100000),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT tenant_discounts_key_requires_channel
        CHECK (channel_key_id IS NULL OR channel_id IS NOT NULL)
);

CREATE UNIQUE INDEX IF NOT EXISTS tenant_discounts_scope_model_key
    ON public.tenant_discounts (tenant_id, alias_id)
    WHERE channel_id IS NULL AND channel_key_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS tenant_discounts_scope_channel_key
    ON public.tenant_discounts (tenant_id, alias_id, channel_id)
    WHERE channel_id IS NOT NULL AND channel_key_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS tenant_discounts_scope_key_key
    ON public.tenant_discounts (tenant_id, alias_id, channel_id, channel_key_id)
    WHERE channel_key_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS tenant_discounts_tenant_idx
    ON public.tenant_discounts (tenant_id, status);
CREATE INDEX IF NOT EXISTS tenant_discounts_alias_idx
    ON public.tenant_discounts (alias_id, status);

ALTER TABLE public.usage_request_items
    ADD COLUMN IF NOT EXISTS channel_discount_bp integer NOT NULL DEFAULT 10000,
    ADD COLUMN IF NOT EXISTS sale_discount_source text NOT NULL DEFAULT 'none',
    ADD COLUMN IF NOT EXISTS channel_key_id uuid,
    ADD COLUMN IF NOT EXISTS channel_key_label text NOT NULL DEFAULT '';

ALTER TABLE public.usage_request_items
    DROP CONSTRAINT IF EXISTS usage_request_items_channel_discount_bp_check;
ALTER TABLE public.usage_request_items
    ADD CONSTRAINT usage_request_items_channel_discount_bp_check
    CHECK (channel_discount_bp >= 1 AND channel_discount_bp <= 100000);

ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules', 'model_versions',
        'virtual_keys', 'tenants', 'users', 'holiday_calendar',
        'tenant_discounts'));

DROP TRIGGER IF EXISTS trg_tenant_discounts_config_revision ON public.tenant_discounts;
CREATE TRIGGER trg_tenant_discounts_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.tenant_discounts
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

COMMENT ON COLUMN public.model_aliases.discount_bp IS '模型默认售价折扣万分比整数：10000 = 1.0 倍无折扣，10000 以下为折扣，范围 1~100000';
COMMENT ON COLUMN public.channels.cost_discount_bp IS '渠道采购成本折扣万分比整数：作用于该渠道所有模型的上游成本，5000 = 5 折，范围 1~100000';
COMMENT ON TABLE public.tenant_discounts IS '租户专属售价折扣规则：租户+模型必填，可选渠道/上游 Key 细化；同一请求仅命中一条最具体规则，不叠乘';
COMMENT ON COLUMN public.tenant_discounts.tenant_id IS '适用租户，外键关联 tenants.id；租户删除时级联删除规则';
COMMENT ON COLUMN public.tenant_discounts.alias_id IS '适用模型别名，外键关联 model_aliases.id；模型删除时级联删除规则';
COMMENT ON COLUMN public.tenant_discounts.channel_id IS '可选：限定渠道，外键关联 channels.id；为空表示不限渠道';
COMMENT ON COLUMN public.tenant_discounts.channel_key_id IS '可选：限定上游渠道密钥，外键关联 channel_keys.id；非空时必须指定 channel_id';
COMMENT ON COLUMN public.tenant_discounts.discount_bp IS '租户专属售价折扣万分比整数，10000 = 1.0 倍，范围 1~100000';
COMMENT ON COLUMN public.tenant_discounts.status IS '规则状态枚举：active 启用、disabled 停用；仅 active 参与网关快照与匹配';
COMMENT ON COLUMN public.usage_request_items.channel_discount_bp IS '本次请求最终结算渠道实际使用的成本折扣万分比快照，历史数据默认 10000';
COMMENT ON COLUMN public.usage_request_items.sale_discount_source IS '本次请求生效售价折扣来源快照：tenant_discount / tenant_group / model_discount / none';
COMMENT ON COLUMN public.usage_request_items.channel_key_id IS '本次请求最终成功尝试使用的上游渠道密钥 ID 快照，可空，不建外键以保留历史';
COMMENT ON COLUMN public.usage_request_items.channel_key_label IS '本次请求最终成功尝试使用的上游渠道密钥展示名称快照，默认空字符串';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups/billing_items/usage_mappings/model_price_items/billing_schedules/model_versions/virtual_keys/tenants/users/holiday_calendar/tenant_discounts';
