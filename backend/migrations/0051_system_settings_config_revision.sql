-- 0051_system_settings_config_revision.sql
-- 平台限流默认配置等 system_settings 变更需要驱动网关快照刷新：
-- 1. config_revisions.table_name 白名单增加 system_settings；
-- 2. mf_bump_config_revision() 支持以 system_settings.key 作为行标识；
-- 3. system_settings 增加 AFTER INSERT/UPDATE/DELETE 触发器；
-- 4. 更新中文 COMMENT。
-- 可重复执行幂等；0001~0050 未改动。

ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'model_versions', 'route_targets', 'model_prices',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules',
        'virtual_keys', 'tenants', 'users', 'holiday_calendar',
        'tenant_discounts', 'system_settings'));

CREATE OR REPLACE FUNCTION public.mf_bump_config_revision() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    v_row jsonb;
    v_row_key jsonb;
    v_row_id text;
    v_summary text;
    v_detail jsonb;
BEGIN
    IF TG_OP = 'DELETE' THEN
        v_row := to_jsonb(OLD);
    ELSE
        v_row := to_jsonb(NEW);
    END IF;
    v_row_key := COALESCE(v_row->'id', v_row->'date', v_row->'key');
    v_row_id := v_row_key #>> '{}';
    IF TG_OP = 'DELETE' THEN
        v_summary := format('%s deleted %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('old_id', v_row_key);
    ELSIF TG_OP = 'UPDATE' THEN
        v_summary := format('%s updated %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('new_id', v_row_key);
    ELSE
        v_summary := format('%s created %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('new_id', v_row_key);
    END IF;
    INSERT INTO public.config_revisions (table_name, op, row_id, summary, detail)
    VALUES (TG_TABLE_NAME, lower(TG_OP), v_row_id, v_summary, v_detail);
    RETURN NULL;
END;
$$;

DROP TRIGGER IF EXISTS trg_system_settings_config_revision ON public.system_settings;
CREATE TRIGGER trg_system_settings_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.system_settings
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

COMMENT ON TABLE public.config_revisions IS '配置变更版本流水，由 17 张配置表上的 AFTER 触发器自动写入；id 即单调递增的 revision';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/model_versions/route_targets/model_prices/billing_items/usage_mappings/model_price_items/billing_schedules/virtual_keys/tenants/users/holiday_calendar/tenant_discounts/system_settings';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 17 张配置表各写一行 config_revisions，仅保存主键摘要';
COMMENT ON COLUMN public.system_settings.key IS '设置键，主键；白名单由应用层 settings::dto::DEFINITIONS 维护（含 platform_name/portal 开关/fx 配置/platform_rate_limit_* 平台默认限流配置）';
