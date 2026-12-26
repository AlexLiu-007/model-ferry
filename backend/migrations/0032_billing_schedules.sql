-- 0032_billing_schedules.sql
-- REQ-044：时段规则迁入系统设置 + 模型价格选择是否启用
-- 1. 新建 billing_schedules 规则库（name 唯一 lower(name)、timezone/holiday_calendar/rules、创建/更新人）；
-- 2. 种子内置规则「DeepSeek 分时（工作日高峰）」（幂等，WHERE NOT EXISTS）；
-- 3. model_prices 增加 schedule_id 可空外键，回填既有内嵌 schedule（非空 rules）
--    按 (timezone, holiday_calendar, rules) 规范化 JSON 去重生成命名规则并关联，
--    空 {} 保持 schedule_id NULL，随后删除内嵌 schedule 列；
-- 4. config_revisions 白名单与触发器覆盖 billing_schedules。
-- 迁移可重复执行（幂等）：DDL 使用 IF NOT EXISTS/IF EXISTS，种子用 WHERE NOT EXISTS，
-- 回填仅在 model_prices.schedule 列存在时执行。

CREATE TABLE IF NOT EXISTS public.billing_schedules (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    timezone text NOT NULL DEFAULT 'Asia/Shanghai',
    holiday_calendar text NOT NULL DEFAULT '',
    rules jsonb NOT NULL DEFAULT '[]'::jsonb,
    created_by uuid,
    updated_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS billing_schedules_name_lower_key
    ON public.billing_schedules (lower(name));

-- 内置 DeepSeek 分时预设：工作日 09:00-12:00 / 14:00-18:00 为 1 倍，其余时段 0.5 倍（不写 holiday 条件）。
INSERT INTO public.billing_schedules (name, description, timezone, holiday_calendar, rules)
SELECT
    'DeepSeek 分时（工作日高峰）',
    '内置分时预设：工作日高峰 1 倍、其余时段 0.5 倍（节假日暂不单独处理）',
    'Asia/Shanghai',
    '',
    '[
        {"key":"peak-am","when":{"days":"mon-fri","time":["09:00-12:00"]},"multiplier_bp":10000},
        {"key":"peak-pm","when":{"days":"mon-fri","time":["14:00-18:00"]},"multiplier_bp":10000},
        {"key":"off-peak","when":{},"multiplier_bp":5000}
    ]'::jsonb
WHERE NOT EXISTS (
    SELECT 1 FROM public.billing_schedules
    WHERE lower(name) = lower('DeepSeek 分时（工作日高峰）')
);

ALTER TABLE public.model_prices
    ADD COLUMN IF NOT EXISTS schedule_id uuid REFERENCES public.billing_schedules(id);

-- 回填既有内嵌 schedule：按 (timezone, holiday_calendar, rules) 去重创建规则并关联；
-- 空对象 / 无 rules / rules 为空数组保持 NULL；名称优先「模型 <alias> 时段规则」，重名追加序号。
DO $$
DECLARE
    r record;
    v_id uuid;
    v_base text;
    v_name text;
    v_suffix integer;
    v_counter integer := 0;
BEGIN
    IF EXISTS (
        SELECT 1
        FROM information_schema.columns
        WHERE table_schema = 'public'
          AND table_name = 'model_prices'
          AND column_name = 'schedule'
    ) THEN
        FOR r IN
            SELECT
                COALESCE(NULLIF(btrim(p.schedule->>'timezone'), ''), 'Asia/Shanghai') AS timezone,
                COALESCE(p.schedule->>'holiday_calendar', '') AS holiday_calendar,
                p.schedule->'rules' AS rules,
                min(a.name) AS alias_name,
                min(p.created_at) AS first_created_at
            FROM public.model_prices p
            LEFT JOIN public.model_aliases a ON a.id = p.alias_id
            WHERE jsonb_typeof(p.schedule) = 'object'
              AND jsonb_typeof(p.schedule->'rules') = 'array'
              AND jsonb_array_length(p.schedule->'rules') > 0
            GROUP BY 1, 2, 3
            ORDER BY first_created_at ASC, alias_name ASC NULLS LAST, 1 ASC, 2 ASC
        LOOP
            v_counter := v_counter + 1;
            IF r.alias_name IS NOT NULL AND btrim(r.alias_name) <> '' THEN
                v_base := '模型 ' || btrim(r.alias_name) || ' 时段规则';
            ELSE
                v_base := '迁移时段规则 ' || v_counter::text;
            END IF;
            v_name := v_base;
            v_suffix := 2;
            WHILE EXISTS (
                SELECT 1 FROM public.billing_schedules WHERE lower(name) = lower(v_name)
            ) LOOP
                v_name := v_base || ' ' || v_suffix::text;
                v_suffix := v_suffix + 1;
            END LOOP;

            INSERT INTO public.billing_schedules
                (name, description, timezone, holiday_calendar, rules)
            VALUES
                (v_name, '由模型价格内嵌时段规则迁移生成', r.timezone, r.holiday_calendar, r.rules)
            RETURNING id INTO v_id;

            UPDATE public.model_prices p
            SET schedule_id = v_id
            WHERE jsonb_typeof(p.schedule) = 'object'
              AND jsonb_typeof(p.schedule->'rules') = 'array'
              AND jsonb_array_length(p.schedule->'rules') > 0
              AND COALESCE(NULLIF(btrim(p.schedule->>'timezone'), ''), 'Asia/Shanghai') = r.timezone
              AND COALESCE(p.schedule->>'holiday_calendar', '') = r.holiday_calendar
              AND p.schedule->'rules' = r.rules;
        END LOOP;
    END IF;
END
$$;

ALTER TABLE public.model_prices DROP COLUMN IF EXISTS schedule;

-- config_revisions 白名单与触发器新增 billing_schedules。
ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules'));

DROP TRIGGER IF EXISTS trg_billing_schedules_config_revision ON public.billing_schedules;
CREATE TRIGGER trg_billing_schedules_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.billing_schedules
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

-- ---------- 中文注释 ----------
COMMENT ON TABLE public.billing_schedules IS '全局时段规则库：命名分时规则（时区/节假日日历/有序规则数组），模型价格通过 schedule_id 选择是否启用';
COMMENT ON COLUMN public.billing_schedules.id IS '时段规则唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.billing_schedules.name IS '时段规则名称，1~64 字符，按 lower(name) 全局唯一';
COMMENT ON COLUMN public.billing_schedules.description IS '时段规则说明，默认空字符串，最长 500 字符';
COMMENT ON COLUMN public.billing_schedules.timezone IS 'IANA 时区标识，1~64 非空字符，默认 Asia/Shanghai';
COMMENT ON COLUMN public.billing_schedules.holiday_calendar IS '节假日日历标识，可空（默认空字符串），最长 32 字符';
COMMENT ON COLUMN public.billing_schedules.rules IS '有序时段规则数组 JSON：[{key?, when?, multiplier_bp, applies_to?}]，至少 1 条且最后一条 when 为空；multiplier_bp 0~1000000';
COMMENT ON COLUMN public.billing_schedules.created_by IS '创建该时段规则的管理员 ID，可空';
COMMENT ON COLUMN public.billing_schedules.updated_by IS '最近更新该时段规则的管理员 ID，可空';
COMMENT ON COLUMN public.billing_schedules.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.billing_schedules.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON COLUMN public.model_prices.schedule_id IS '启用的时段规则，外键关联 billing_schedules.id；NULL 表示不使用时段规则；响应/快照中的 schedule 由该规则解析为 JSON';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups/billing_items/usage_mappings/model_price_items/billing_schedules';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 11 张配置表各写一行 config_revisions，仅保存 id 摘要';
