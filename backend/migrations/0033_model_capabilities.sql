-- 0033_model_capabilities.sql
-- REQ-045：模型能力字段 + 模型计价币种白名单（CNY/USD）
-- 1. model_aliases 增加输入/输出模态、结构化输出、工具支持、最大上下文/最大输出 tokens 六列与 CHECK；
-- 2. model_prices.currency 增加 CHECK currency IN ('CNY','USD')，若存在其他币种历史行先报错提示人工处理，默认币种改为 CNY；
-- 3. 种子「DeepSeek 分时（工作日高峰）」更新为仅工作日高峰 2 条规则（×2），其余时段按基础价 1×；
-- 4. 既有行自动获得默认值（{text}/{text}/false/false/NULL/NULL）；不改 0001~0032。
-- 迁移可重复执行（幂等）：列使用 ADD COLUMN IF NOT EXISTS，约束先 DROP IF EXISTS 再 ADD，历史数据检查可重复执行，
-- 种子 UPDATE 仅在 rules/description 与目标不一致时更新（不重复写审计/配置版本）。

-- ---------- model_aliases 模型能力字段 ----------
ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS input_modalities text[] NOT NULL DEFAULT ARRAY['text']::text[],
    ADD COLUMN IF NOT EXISTS output_modalities text[] NOT NULL DEFAULT ARRAY['text']::text[],
    ADD COLUMN IF NOT EXISTS supports_structured_output boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS supports_tools boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS max_context_tokens integer,
    ADD COLUMN IF NOT EXISTS max_output_tokens integer;

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_input_modalities_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_input_modalities_check CHECK (
        cardinality(input_modalities) > 0
        AND array_position(input_modalities, NULL) IS NULL
        AND input_modalities <@ ARRAY['text', 'image', 'audio', 'video']::text[]
    );

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_output_modalities_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_output_modalities_check CHECK (
        cardinality(output_modalities) > 0
        AND array_position(output_modalities, NULL) IS NULL
        AND output_modalities <@ ARRAY['text', 'image', 'audio', 'video']::text[]
    );

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_max_context_tokens_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_max_context_tokens_check CHECK (
        max_context_tokens IS NULL OR max_context_tokens > 0
    );

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_max_output_tokens_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_max_output_tokens_check CHECK (
        max_output_tokens IS NULL OR max_output_tokens > 0
    );

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_max_tokens_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_max_tokens_check CHECK (
        max_context_tokens IS NULL
        OR max_output_tokens IS NULL
        OR max_output_tokens <= max_context_tokens
    );

-- ---------- model_prices 计价币种白名单 ----------
-- 先检查历史数据：存在 CNY/USD 之外的行时明确报错，要求人工改为 CNY/USD 后再迁移。
DO $$
DECLARE
    v_invalid text;
BEGIN
    SELECT string_agg(DISTINCT currency, ', ' ORDER BY currency)
    INTO v_invalid
    FROM public.model_prices
    WHERE currency NOT IN ('CNY', 'USD');
    IF v_invalid IS NOT NULL THEN
        RAISE EXCEPTION 'model_prices.currency 存在非 CNY/USD 历史数据（%），请先人工改为 CNY 或 USD 后再执行迁移 0033_model_capabilities.sql', v_invalid;
    END IF;
END
$$;

ALTER TABLE public.model_prices
    DROP CONSTRAINT IF EXISTS model_prices_currency_whitelist_check;
ALTER TABLE public.model_prices
    ADD CONSTRAINT model_prices_currency_whitelist_check CHECK (currency IN ('CNY', 'USD'));

ALTER TABLE public.model_prices
    ALTER COLUMN currency SET DEFAULT 'CNY';

-- ---------- 种子更新：DeepSeek 分时（工作日高峰）仅保留工作日高峰 2 条 ×2 ----------
UPDATE public.billing_schedules
SET rules = '[
        {"key":"peak-am","when":{"days":"mon-fri","time":["09:00-12:00"]},"multiplier_bp":20000},
        {"key":"peak-pm","when":{"days":"mon-fri","time":["14:00-18:00"]},"multiplier_bp":20000}
    ]'::jsonb,
    description = '高峰 2 倍（工作日 09:00-12:00、14:00-18:00），其余时段按基础价（空闲价）1×',
    updated_at = now()
WHERE lower(name) = lower('DeepSeek 分时（工作日高峰）')
  AND (
      rules IS DISTINCT FROM '[
        {"key":"peak-am","when":{"days":"mon-fri","time":["09:00-12:00"]},"multiplier_bp":20000},
        {"key":"peak-pm","when":{"days":"mon-fri","time":["14:00-18:00"]},"multiplier_bp":20000}
    ]'::jsonb
      OR description IS DISTINCT FROM '高峰 2 倍（工作日 09:00-12:00、14:00-18:00），其余时段按基础价（空闲价）1×'
  );

-- ---------- 中文注释 ----------
COMMENT ON COLUMN public.model_aliases.input_modalities IS '输入模态集合 text[]：非空、不允许重复（应用层校验），取值 text/image/audio/video，默认 {text}';
COMMENT ON COLUMN public.model_aliases.output_modalities IS '输出模态集合 text[]：非空、不允许重复（应用层校验），取值 text/image/audio/video，默认 {text}';
COMMENT ON COLUMN public.model_aliases.supports_structured_output IS '是否支持结构化输出，boolean，默认 false';
COMMENT ON COLUMN public.model_aliases.supports_tools IS '是否支持工具/函数调用，boolean，默认 false';
COMMENT ON COLUMN public.model_aliases.max_context_tokens IS '最大上下文 tokens，正整数（1~10000000），可空表示未配置；与 max_output_tokens 同时非空时需满足输出不大于上下文';
COMMENT ON COLUMN public.model_aliases.max_output_tokens IS '最大输出 tokens，正整数（1~10000000），可空表示未配置；不得大于 max_context_tokens';
COMMENT ON COLUMN public.model_prices.currency IS '计价币种，仅支持 CNY（人民币）或 USD（美元），默认 CNY；结算统一折算 CNY';
