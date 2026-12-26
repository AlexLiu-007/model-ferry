-- 0034_model_versions.sql
-- REQ-042：模型版本管理（一个模型别名多版本、同时仅一版生效、路由与售价按版本保留历史）
-- 1. 新建 model_versions（alias_id 外键、version、description、status active/inactive、activated_at、created_by/updated_by、
--    created_at/updated_at）；唯一 (alias_id, lower(version))；部分唯一 (alias_id) WHERE status='active' 保证单活；
--    alias_id 索引；version 格式 CHECK；中文 COMMENT。
-- 2. 为既有每个无版本 model_aliases 建默认版本 v1（active，activated_at=now()）。
-- 3. route_targets/model_prices 增加 version_id（先可空 → 回填既有行到对应别名 v1 → SET NOT NULL，外键 model_versions.id）；
--    保留 alias_id 冗余列；删除旧唯一索引 route_targets(alias_id,channel_id,lower(upstream_model))/model_prices(alias_id)，
--    新建 route_targets(version_id,channel_id,lower(upstream_model))/model_prices(version_id) 唯一索引。
-- 4. model_aliases.max_context_tokens/max_output_tokens 列默认值设为 1000000/128000，
--    并将既有 NULL 行回填为默认值（保留列可空以支持 PATCH 显式 null 清空；输出不超过上下文）。
-- 4b. model_aliases 增加思考模式配置 thinking_enabled boolean NOT NULL DEFAULT true、
--     reasoning_effort text NOT NULL DEFAULT 'high' CHECK IN ('low','medium','high','xhigh','max')；
--     既有行取默认值（开启 + high）。
-- 5. usage_requests/usage_request_items 增加 model_version text NOT NULL DEFAULT ''；
--    usage_requests 增加 version_id uuid（可空快照，无外键）。
-- 6. config_revisions 白名单与触发器覆盖 model_versions；既有配置表触发器保持。
-- 迁移可重复执行（幂等）：DDL 使用 IF NOT EXISTS/IF EXISTS，回填仅处理无版本别名与 version_id 为空的行，
-- 不重复写入 v1，不重复写配置版本；0001~0033 未改动。

CREATE TABLE IF NOT EXISTS public.model_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    alias_id uuid NOT NULL REFERENCES public.model_aliases(id),
    version text NOT NULL,
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'inactive',
    activated_at timestamptz,
    created_by uuid,
    updated_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT model_versions_status_check CHECK (status IN ('active', 'inactive'))
);

ALTER TABLE public.model_versions
    DROP CONSTRAINT IF EXISTS model_versions_version_format_check;
ALTER TABLE public.model_versions
    ADD CONSTRAINT model_versions_version_format_check
    CHECK (version ~ '^[A-Za-z0-9._-]{1,32}$');

CREATE UNIQUE INDEX IF NOT EXISTS model_versions_alias_version_key
    ON public.model_versions (alias_id, lower(version));

-- 同时仅一个版本生效：同一别名最多一行 status='active'。
CREATE UNIQUE INDEX IF NOT EXISTS model_versions_single_active_key
    ON public.model_versions (alias_id) WHERE status = 'active';

CREATE INDEX IF NOT EXISTS model_versions_alias_idx
    ON public.model_versions (alias_id);

-- 为既有且尚无任何版本的模型别名补建默认版本 v1（active）；重跑时不会重复插入。
INSERT INTO public.model_versions (alias_id, version, description, status, activated_at)
SELECT a.id, 'v1', '', 'active', now()
FROM public.model_aliases a
WHERE NOT EXISTS (
    SELECT 1 FROM public.model_versions v WHERE v.alias_id = a.id
);

-- route_targets.version_id：先可空增加外键列，回填后设为 NOT NULL。
ALTER TABLE public.route_targets
    ADD COLUMN IF NOT EXISTS version_id uuid REFERENCES public.model_versions(id);
ALTER TABLE public.model_prices
    ADD COLUMN IF NOT EXISTS version_id uuid REFERENCES public.model_versions(id);

-- 回填既有路由目标到所属别名的 v1 版本。
UPDATE public.route_targets rt
SET version_id = v.id
FROM public.model_versions v
WHERE rt.version_id IS NULL
  AND v.alias_id = rt.alias_id
  AND lower(v.version) = 'v1';

-- 迁移重跑兜底：若某别名已无 v1 版本（如版本被改名），回退到其 active/最早版本。
UPDATE public.route_targets rt
SET version_id = v.id
FROM (
    SELECT DISTINCT ON (alias_id) id, alias_id
    FROM public.model_versions
    ORDER BY alias_id, (status = 'active') DESC, created_at ASC, id ASC
) v
WHERE rt.version_id IS NULL
  AND v.alias_id = rt.alias_id;

-- 回填既有价格表到所属别名的 v1 版本。
UPDATE public.model_prices p
SET version_id = v.id
FROM public.model_versions v
WHERE p.version_id IS NULL
  AND v.alias_id = p.alias_id
  AND lower(v.version) = 'v1';

UPDATE public.model_prices p
SET version_id = v.id
FROM (
    SELECT DISTINCT ON (alias_id) id, alias_id
    FROM public.model_versions
    ORDER BY alias_id, (status = 'active') DESC, created_at ASC, id ASC
) v
WHERE p.version_id IS NULL
  AND v.alias_id = p.alias_id;

ALTER TABLE public.route_targets ALTER COLUMN version_id SET NOT NULL;
ALTER TABLE public.model_prices ALTER COLUMN version_id SET NOT NULL;

-- 唯一约束从别名级切换为版本级；alias_id 冗余列保留用于兼容查询/审计。
ALTER TABLE public.route_targets DROP CONSTRAINT IF EXISTS route_targets_unique_key;
DROP INDEX IF EXISTS public.route_targets_unique_key;
CREATE UNIQUE INDEX IF NOT EXISTS route_targets_version_unique_key
    ON public.route_targets (version_id, channel_id, lower(upstream_model));
CREATE INDEX IF NOT EXISTS route_targets_version_idx
    ON public.route_targets (version_id);

ALTER TABLE public.model_prices DROP CONSTRAINT IF EXISTS model_prices_alias_id_key;
DROP INDEX IF EXISTS public.model_prices_alias_id_key;
CREATE UNIQUE INDEX IF NOT EXISTS model_prices_version_key
    ON public.model_prices (version_id);

-- 模型能力上限默认值：新写入缺省 1000000/128000；既有 NULL 行回填，同时保持列可空以支持 PATCH 显式 null 清空。
-- 仅在列默认值尚未切换时执行（重跑迁移不再回填，避免覆盖应用层显式 null 清空的数据）。
DO $$
DECLARE
    v_context_default text;
BEGIN
    SELECT column_default
    INTO v_context_default
    FROM information_schema.columns
    WHERE table_schema = 'public'
      AND table_name = 'model_aliases'
      AND column_name = 'max_context_tokens';
    IF v_context_default IS DISTINCT FROM '1000000' THEN
        EXECUTE 'ALTER TABLE public.model_aliases
            ALTER COLUMN max_context_tokens SET DEFAULT 1000000,
            ALTER COLUMN max_output_tokens SET DEFAULT 128000';
        -- 先回填上下文（若已有更大的输出上限则至少提升到输出上限，避免违反 output<=context CHECK）。
        UPDATE public.model_aliases
        SET max_context_tokens = GREATEST(1000000, COALESCE(max_output_tokens, 0))
        WHERE max_context_tokens IS NULL;
        -- 再回填输出上限（不超过上下文，正常历史行即 128000）。
        UPDATE public.model_aliases
        SET max_output_tokens = LEAST(128000, max_context_tokens)
        WHERE max_output_tokens IS NULL;
    END IF;
END
$$;

-- 思考模式配置（REQ-042 追加 AC-004n）：默认开启、推理强度 high；枚举 CHECK；可幂等重跑。
ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS thinking_enabled boolean NOT NULL DEFAULT true;
ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS reasoning_effort text NOT NULL DEFAULT 'high';
ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_reasoning_effort_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_reasoning_effort_check
    CHECK (reasoning_effort IN ('low', 'medium', 'high', 'xhigh', 'max'));

-- 用量记录补充版本标签/版本 ID 快照（仅追加历史字段，无外键）。
ALTER TABLE public.usage_requests
    ADD COLUMN IF NOT EXISTS model_version text NOT NULL DEFAULT '';
ALTER TABLE public.usage_requests
    ADD COLUMN IF NOT EXISTS version_id uuid;
ALTER TABLE public.usage_request_items
    ADD COLUMN IF NOT EXISTS model_version text NOT NULL DEFAULT '';

-- config_revisions 白名单与触发器新增 model_versions。
ALTER TABLE public.config_revisions DROP CONSTRAINT IF EXISTS chk_config_revisions_table;
ALTER TABLE public.config_revisions
    ADD CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups',
        'billing_items', 'usage_mappings', 'model_price_items',
        'billing_schedules', 'model_versions'));

DROP TRIGGER IF EXISTS trg_model_versions_config_revision ON public.model_versions;
CREATE TRIGGER trg_model_versions_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.model_versions
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

-- ---------- 中文注释 ----------
COMMENT ON TABLE public.model_versions IS '模型版本表：一个模型别名可有多版本，同时仅一个 active 版本生效；新请求只走 active 版本的路由与价格，历史版本及售价保留';
COMMENT ON COLUMN public.model_versions.id IS '模型版本唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.model_versions.alias_id IS '所属模型别名，外键关联 model_aliases.id；同一别名下按 lower(version) 唯一且最多一个 active 版本';
COMMENT ON COLUMN public.model_versions.version IS '版本号，1~32 字符，仅允许字母数字与 . _ -；同一别名下按小写形式唯一';
COMMENT ON COLUMN public.model_versions.description IS '版本说明，默认空字符串，最长 500 字符';
COMMENT ON COLUMN public.model_versions.status IS '版本状态枚举：active 生效、inactive 停用，默认 inactive；部分唯一索引保证同一别名同时仅一个 active';
COMMENT ON COLUMN public.model_versions.activated_at IS '最近一次切换为生效版本的时间（带时区），可空；从未生效的版本为空';
COMMENT ON COLUMN public.model_versions.created_by IS '创建该版本的管理员 ID，可空，不建外键以保留历史';
COMMENT ON COLUMN public.model_versions.updated_by IS '最近更新该版本的管理员 ID，可空，不建外键以保留历史';
COMMENT ON COLUMN public.model_versions.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.model_versions.updated_at IS '最后更新时间（带时区），默认当前时间；更新/激活时显式刷新';

COMMENT ON COLUMN public.route_targets.version_id IS '所属模型版本，外键关联 model_versions.id，非空；唯一约束为 (version_id, channel_id, lower(upstream_model))，alias_id 为冗余列';
COMMENT ON COLUMN public.route_targets.alias_id IS '所属模型别名，外键关联 model_aliases.id，冗余列（与 version_id 所属别名一致，便于按别名查询/审计）';
COMMENT ON TABLE public.route_targets IS '模型版本的路由目标，保存渠道、上游模型名与优先级/权重/变换/协议/能力覆盖；按版本隔离，网关仅使用 active 版本路由';

COMMENT ON COLUMN public.model_prices.version_id IS '所属模型版本，外键关联 model_versions.id，非空且唯一（一个版本一份价格表）；历史版本价格独立保留';
COMMENT ON COLUMN public.model_prices.alias_id IS '所属模型别名，外键关联 model_aliases.id，冗余列（与 version_id 所属别名一致，便于按别名查询/审计）';
COMMENT ON TABLE public.model_prices IS '模型版本价格表，每个模型版本一行；币种为定价币种（CNY/USD），金额明细见 model_price_items（整数 micro 定价币种）';

COMMENT ON COLUMN public.model_aliases.max_context_tokens IS '最大上下文 tokens，正整数（1~10000000），默认 1000000；可显式置空（PATCH null 清空）；与 max_output_tokens 同时非空时需满足输出不大于上下文';
COMMENT ON COLUMN public.model_aliases.max_output_tokens IS '最大输出 tokens，正整数（1~10000000），默认 128000；可显式置空（PATCH null 清空）；不得大于 max_context_tokens';
COMMENT ON COLUMN public.model_aliases.thinking_enabled IS '思考模式开关，布尔值，默认 true（开启）；关闭时不启用推理并忽略推理强度配置';
COMMENT ON COLUMN public.model_aliases.reasoning_effort IS '默认推理强度，枚举 low/medium/high/xhigh/max，默认 high；请求未传 effort 时使用该配置';
COMMENT ON COLUMN public.usage_requests.model_version IS '请求所用模型版本标签快照（如 v1），默认空字符串；历史请求不随版本切换变化';
COMMENT ON COLUMN public.usage_requests.version_id IS '请求所用模型版本 ID 快照，可空，不建外键以保留历史';
COMMENT ON COLUMN public.usage_request_items.model_version IS '扣费明细所用模型版本标签快照，默认空字符串；历史明细不随版本切换变化';

COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups/billing_items/usage_mappings/model_price_items/billing_schedules/model_versions';
COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 12 张配置表各写一行 config_revisions，仅保存 id 摘要';
