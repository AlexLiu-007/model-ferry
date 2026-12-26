-- 0035_model_reasoning_efforts.sql
-- REQ-046：模型推理强度由单值 reasoning_effort 改为多选集合 reasoning_efforts
-- 1. 删除 model_aliases.reasoning_effort（单值列，REQ-042 添加）；
-- 2. 新增 model_aliases.reasoning_efforts text[] NOT NULL DEFAULT ARRAY['low','medium','high','xhigh','max']::text[]；
--    既有行由 ADD COLUMN ... NOT NULL DEFAULT 自动回填为默认全选 5 档；
-- 3. CHECK model_aliases_reasoning_efforts_check：非空、无 NULL 元素且每个元素 ∈ ('low','medium','high','xhigh','max')；
--    说明：PostgreSQL 的 CHECK 约束不允许子查询，无法在数据库层简洁地校验数组元素唯一性；
--    因此 DB CHECK 仅做非空 + 取值子集（含拒绝 NULL 元素）双保险，重复值由应用层校验并返回 400 invalid_request。
-- 4. 中文 COMMENT 说明默认值、取值枚举、唯一性由应用层校验及网关映射/回退规则。
-- 迁移可重复执行（幂等）：DROP COLUMN IF EXISTS / ADD COLUMN IF NOT EXISTS / 约束名存在性守卫；
-- 0001~0034 未改动（0034 已合并并用于真实库，不修改其 checksum）。

-- ---------- 删除旧单值列 ----------
ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_reasoning_effort_check;
ALTER TABLE public.model_aliases
    DROP COLUMN IF EXISTS reasoning_effort;

-- ---------- 新增多选推理强度集合列 ----------
-- 列新增时 PostgreSQL 会以默认值回填既有行；重跑时 IF NOT EXISTS 跳过，保留应用层已保存的选择。
ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS reasoning_efforts text[] NOT NULL
        DEFAULT ARRAY['low', 'medium', 'high', 'xhigh', 'max']::text[];

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_constraint
        WHERE conrelid = 'public.model_aliases'::regclass
          AND conname = 'model_aliases_reasoning_efforts_check'
    ) THEN
        ALTER TABLE public.model_aliases
            ADD CONSTRAINT model_aliases_reasoning_efforts_check CHECK (
                cardinality(reasoning_efforts) > 0
                AND array_position(reasoning_efforts, NULL) IS NULL
                AND reasoning_efforts <@ ARRAY['low', 'medium', 'high', 'xhigh', 'max']::text[]
            );
    END IF;
END
$$;

-- ---------- 中文注释 ----------
COMMENT ON COLUMN public.model_aliases.reasoning_efforts IS
    '模型支持的推理强度多选集合，text[] 非空，默认全选 {low,medium,high,xhigh,max}；取值仅允许 low/medium/high/xhigh/max，DB CHECK 保证非空且为子集，不允许重复值由应用层校验（重复返回 400 invalid_request）；网关映射：请求 effort 按 minimal→low、low→low、medium→high、high→high、xhigh→high、max→max、ultra→max 得到目标档，未传 effort 时目标档默认 high；目标档不在所选集合时取集合中不高于目标档的最高档，否则取集合最低档；thinking_enabled=false 时忽略该配置';
