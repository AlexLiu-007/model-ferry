-- 0037_gateway_config_revisions.sql
-- REQ-037：内部网关快照所需配置版本触发器补全
-- 1. config_revisions.table_name 白名单扩展 virtual_keys / tenants / users / holiday_calendar；
-- 2. mf_bump_config_revision() 兼容无 id 主键的 holiday_calendar（取 date 作为行标识），
--    既有 12 张配置表行为保持不变；
-- 3. 为 virtual_keys / tenants / users / holiday_calendar 新增 AFTER INSERT/UPDATE/DELETE 触发器，
--    使密钥审批/启停/限额/白名单、租户状态/分组、用户状态、节假日变更均能触发 config_revision 递增；
-- 4. 更新中文 COMMENT。
-- 迁移可重复执行（幂等）：DROP CONSTRAINT IF EXISTS / ADD CONSTRAINT、CREATE OR REPLACE FUNCTION、
-- DROP TRIGGER IF EXISTS / CREATE TRIGGER；0001~0036 未改动。

ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules', 'model_versions',
        'virtual_keys', 'tenants', 'users', 'holiday_calendar'));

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
    v_row_key := COALESCE(v_row->'id', v_row->'date');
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

DROP TRIGGER IF EXISTS trg_virtual_keys_config_revision ON public.virtual_keys;
CREATE TRIGGER trg_virtual_keys_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.virtual_keys
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

DROP TRIGGER IF EXISTS trg_tenants_config_revision ON public.tenants;
CREATE TRIGGER trg_tenants_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.tenants
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

DROP TRIGGER IF EXISTS trg_users_config_revision ON public.users;
CREATE TRIGGER trg_users_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.users
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

DROP TRIGGER IF EXISTS trg_holiday_calendar_config_revision ON public.holiday_calendar;
CREATE TRIGGER trg_holiday_calendar_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.holiday_calendar
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

-- ---------- 中文注释更新 ----------
COMMENT ON TABLE public.config_revisions IS '配置变更版本流水，由 16 张配置表上的 AFTER 触发器自动写入；id 即单调递增的 revision';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups/billing_items/usage_mappings/model_price_items/billing_schedules/model_versions/virtual_keys/tenants/users/holiday_calendar';
COMMENT ON COLUMN public.config_revisions.row_id IS '变更行的主键文本快照（触发器取 NEW.id/OLD.id，holiday_calendar 取 date），便于按行追溯；不复制任何敏感列';
COMMENT ON COLUMN public.config_revisions.summary IS '人类可读的变更摘要，形如 "<表名> created|updated|deleted <row_id>"';
COMMENT ON COLUMN public.config_revisions.detail IS '变更详情 JSON，仅含 new_id/old_id 等非敏感摘要；channel_keys / virtual_keys 不复制 secret/ciphertext/hash';
COMMENT ON COLUMN public.config_revisions.author_type IS '变更来源类型，默认 system（数据库触发器写入）；未来可按会话变量增强为 admin/portal_user';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 16 张配置表各写一行 config_revisions，仅保存主键摘要';
