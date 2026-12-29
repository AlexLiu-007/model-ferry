-- 0052_tenant_rate_limit_rules.sql
-- 租户限流规则化：
-- 1. 新建 tenant_rate_limits（租户必填、模型可选；模型为空表示租户级规则）；
-- 2. 回填 0050 中 tenants.rpm_limit/tpm_limit 到租户级规则并移除租户列；
-- 3. tenant_rate_limits 纳入 config_revisions 白名单并挂变更触发器，驱动网关快照刷新。
-- 可重复执行幂等；0050/0051 未改动。

CREATE TABLE IF NOT EXISTS public.tenant_rate_limits (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id) ON DELETE CASCADE,
    alias_id uuid REFERENCES public.model_aliases(id) ON DELETE CASCADE,
    rpm_limit bigint CHECK (rpm_limit IS NULL OR (rpm_limit > 0 AND rpm_limit <= 1000000)),
    tpm_limit bigint CHECK (tpm_limit IS NULL OR (tpm_limit > 0 AND tpm_limit <= 1000000000)),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT tenant_rate_limits_any_limit
        CHECK (rpm_limit IS NOT NULL OR tpm_limit IS NOT NULL)
);

CREATE UNIQUE INDEX IF NOT EXISTS tenant_rate_limits_tenant_scope_uidx
    ON public.tenant_rate_limits (tenant_id)
    WHERE alias_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS tenant_rate_limits_model_scope_uidx
    ON public.tenant_rate_limits (tenant_id, alias_id)
    WHERE alias_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS tenant_rate_limits_tenant_idx
    ON public.tenant_rate_limits (tenant_id);

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'public'
          AND table_name = 'tenants'
          AND column_name = 'rpm_limit'
    ) THEN
        EXECUTE $sql$
            INSERT INTO public.tenant_rate_limits (tenant_id, rpm_limit, tpm_limit)
            SELECT id, rpm_limit, tpm_limit
            FROM public.tenants
            WHERE rpm_limit IS NOT NULL OR tpm_limit IS NOT NULL
            ON CONFLICT DO NOTHING
        $sql$;
    END IF;
END
$$;

ALTER TABLE public.tenants
    DROP COLUMN IF EXISTS rpm_limit,
    DROP COLUMN IF EXISTS tpm_limit;

ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'model_versions', 'route_targets', 'model_prices',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules',
        'virtual_keys', 'tenants', 'users', 'holiday_calendar',
        'tenant_discounts', 'system_settings', 'tenant_rate_limits'));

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

DROP TRIGGER IF EXISTS trg_tenant_rate_limits_config_revision ON public.tenant_rate_limits;
CREATE TRIGGER trg_tenant_rate_limits_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.tenant_rate_limits
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

COMMENT ON TABLE public.tenant_rate_limits IS '租户限流规则：tenant_id 必填；alias_id 为空表示租户级规则（聚合租户全部请求），非空表示租户+模型规则；同一作用域唯一';
COMMENT ON COLUMN public.tenant_rate_limits.tenant_id IS '适用租户，外键关联 tenants.id；租户删除时级联删除规则';
COMMENT ON COLUMN public.tenant_rate_limits.alias_id IS '可选：适用模型别名，外键关联 model_aliases.id；为空表示租户级规则，非空表示租户+模型规则';
COMMENT ON COLUMN public.tenant_rate_limits.rpm_limit IS '每分钟请求数（RPM）限额；NULL 表示该维度不限制';
COMMENT ON COLUMN public.tenant_rate_limits.tpm_limit IS '每分钟 Token 数（TPM）限额；NULL 表示该维度不限制';
COMMENT ON TABLE public.config_revisions IS '配置变更版本流水，由 18 张配置表上的 AFTER 触发器自动写入；id 即单调递增的 revision';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/model_versions/route_targets/model_prices/billing_items/usage_mappings/model_price_items/billing_schedules/virtual_keys/tenants/users/holiday_calendar/tenant_discounts/system_settings/tenant_rate_limits';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 18 张配置表各写一行 config_revisions，仅保存主键摘要';
