-- 0047_remove_tenant_groups.sql
-- 移除租户分组体系：售价折扣仅保留「租户专属折扣 > 模型默认折扣 > 1×」与渠道成本折扣；
-- 1. 删除 tenants.group_id（含其外键/索引）；
-- 2. 删除 groups 表（其配置版本触发器随表删除）；
-- 3. config_revisions 白名单移除 groups；
-- 4. 保留 usage_request_items.group_multiplier_bp 作为历史生效售价折扣快照字段（字段名兼容保留）；
-- 5. 可重复执行幂等；0001~0046 未改动。

ALTER TABLE public.tenants DROP COLUMN IF EXISTS group_id;
DROP TABLE IF EXISTS public.groups;

ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'model_versions', 'route_targets', 'model_prices',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules',
        'virtual_keys', 'tenants', 'users', 'holiday_calendar',
        'tenant_discounts'));

COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/model_versions/route_targets/model_prices/billing_items/usage_mappings/model_price_items/billing_schedules/virtual_keys/tenants/users/holiday_calendar/tenant_discounts';
COMMENT ON COLUMN public.usage_request_items.group_multiplier_bp IS '本次请求生效售价折扣倍率快照（万分比），历史字段名保留';
