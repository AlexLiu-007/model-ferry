-- 0031_usage_mapping_protocol.sql
-- REQ-040：用量映射协议维度（同一模型多协议接入）
-- 1. route_targets 增加 protocols text[]（有序、非空、协议白名单子集，默认 {openai_chat}）+ GIN 索引；
-- 2. channels 增加 protocol_base_urls jsonb（协议 code -> 按协议覆盖的 Base URL，默认 {}）；
-- 3. usage_mappings 增加 protocol_code，将既有 provider 作用域映射按 provider code -> 默认协议迁移为协议模板，
--    删除剩余 provider 行与 provider_id 列/FK/旧索引/旧 CHECK，改为 protocol_code/alias_id 二选一 CHECK，
--    新建 (protocol_code, item_code) 部分唯一索引并种子全部 20 个协议模板。
-- 迁移可重复执行（幂等）：所有 DDL 使用 IF EXISTS/IF NOT EXISTS，数据迁移仅在 provider_id 列存在时执行，种子使用 ON CONFLICT DO NOTHING。

-- ---------- route_targets.protocols ----------
ALTER TABLE public.route_targets
    ADD COLUMN IF NOT EXISTS protocols text[] NOT NULL DEFAULT ARRAY['openai_chat']::text[];

ALTER TABLE public.route_targets
    DROP CONSTRAINT IF EXISTS route_targets_protocols_check;
ALTER TABLE public.route_targets
    ADD CONSTRAINT route_targets_protocols_check CHECK (
        cardinality(protocols) > 0
        AND array_position(protocols, NULL) IS NULL
        AND protocols <@ ARRAY[
            'openai_chat', 'openai_responses', 'openai_realtime', 'openai_images', 'openai_audio',
            'anthropic_messages', 'gemini_generate_content', 'bedrock_converse',
            'deepseek_chat', 'moonshot_chat', 'moonshot_messages', 'dashscope_chat',
            'ark_chat', 'ark_images', 'ark_video', 'zhipu_chat',
            'minimax_chat', 'minimax_messages', 'openrouter_chat', 'xai_chat'
        ]::text[]
    );

CREATE INDEX IF NOT EXISTS route_targets_protocols_gin_idx
    ON public.route_targets USING gin (protocols);

-- ---------- channels.protocol_base_urls ----------
ALTER TABLE public.channels
    ADD COLUMN IF NOT EXISTS protocol_base_urls jsonb NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE public.channels
    DROP CONSTRAINT IF EXISTS channels_protocol_base_urls_check;
ALTER TABLE public.channels
    ADD CONSTRAINT channels_protocol_base_urls_check
    CHECK (jsonb_typeof(protocol_base_urls) = 'object');

-- ---------- usage_mappings 协议维度 ----------
ALTER TABLE public.usage_mappings
    ADD COLUMN IF NOT EXISTS protocol_code text;

CREATE UNIQUE INDEX IF NOT EXISTS usage_mappings_protocol_key
    ON public.usage_mappings (protocol_code, item_code)
    WHERE protocol_code IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS usage_mappings_alias_key
    ON public.usage_mappings (alias_id, item_code)
    WHERE alias_id IS NOT NULL;

-- 先删除引用 provider_id 的旧 CHECK（usage_mappings_scope_check 原为 provider_id/alias_id 二选一），
-- 否则迁移生成的 protocol_code 行会违反旧约束。
DO $$
DECLARE
    constraint_name text;
BEGIN
    FOR constraint_name IN
        SELECT con.conname
        FROM pg_constraint con
        WHERE con.conrelid = 'public.usage_mappings'::regclass
          AND con.contype = 'c'
          AND pg_get_constraintdef(con.oid) ILIKE '%provider_id%'
    LOOP
        EXECUTE format('ALTER TABLE public.usage_mappings DROP CONSTRAINT IF EXISTS %I', constraint_name);
    END LOOP;
END
$$;

-- 将既有 provider 作用域映射按 provider code -> 默认协议迁移为协议模板（冲突保留已迁移/已存在的 protocol 行）。
DO $$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM information_schema.columns
        WHERE table_schema = 'public'
          AND table_name = 'usage_mappings'
          AND column_name = 'provider_id'
    ) THEN
        EXECUTE $migrate$
            INSERT INTO public.usage_mappings (protocol_code, item_code, config, status)
            SELECT mapped.protocol_code, mapped.item_code, mapped.config, mapped.status
            FROM (
                SELECT CASE lower(p.code)
                        WHEN 'openai' THEN 'openai_chat'
                        WHEN 'anthropic' THEN 'anthropic_messages'
                        WHEN 'gemini' THEN 'gemini_generate_content'
                        WHEN 'bedrock' THEN 'bedrock_converse'
                        WHEN 'deepseek' THEN 'deepseek_chat'
                        WHEN 'moonshot' THEN 'moonshot_chat'
                        WHEN 'kimi' THEN 'moonshot_chat'
                        WHEN 'qwen' THEN 'dashscope_chat'
                        WHEN 'dashscope' THEN 'dashscope_chat'
                        WHEN 'ark' THEN 'ark_chat'
                        WHEN 'volcengine' THEN 'ark_chat'
                        WHEN 'zhipu' THEN 'zhipu_chat'
                        WHEN 'minimax' THEN 'minimax_chat'
                        WHEN 'openrouter' THEN 'openrouter_chat'
                        WHEN 'xai' THEN 'xai_chat'
                        ELSE NULL
                    END AS protocol_code,
                    u.item_code,
                    u.config,
                    u.status,
                    u.updated_at,
                    u.id
                FROM public.usage_mappings u
                JOIN public.providers p ON p.id = u.provider_id
                WHERE u.provider_id IS NOT NULL
            ) mapped
            WHERE mapped.protocol_code IS NOT NULL
            ORDER BY mapped.updated_at DESC, mapped.id ASC
            ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO NOTHING;
        $migrate$;
        EXECUTE 'DELETE FROM public.usage_mappings WHERE provider_id IS NOT NULL';
    END IF;
END
$$;

-- 删除旧唯一索引与 provider_id 列（列上的 FK 随列一并删除）。
DROP INDEX IF EXISTS public.usage_mappings_provider_key;
ALTER TABLE public.usage_mappings DROP COLUMN IF EXISTS provider_id;

ALTER TABLE public.usage_mappings
    DROP CONSTRAINT IF EXISTS usage_mappings_scope_check;
ALTER TABLE public.usage_mappings
    ADD CONSTRAINT usage_mappings_scope_check
    CHECK (((protocol_code IS NOT NULL)::int + (alias_id IS NOT NULL)::int) = 1);

-- 种子全部 20 个协议模板（与 backend 内置协议模板一致；已存在/迁移得到的行保留不覆盖）。
INSERT INTO public.usage_mappings (protocol_code, item_code, config, status) VALUES
    ('openai_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens_details.text_tokens","usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1},{"paths":["usage.prompt_tokens_details.image_tokens"],"sign":-1},{"paths":["usage.prompt_tokens_details.audio_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_chat', 'text_output', '{"sources":[{"paths":["usage.completion_tokens_details.text_tokens","usage.completion_tokens"],"sign":1},{"paths":["usage.completion_tokens_details.reasoning_tokens"],"sign":-1},{"paths":["usage.completion_tokens_details.audio_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_chat', 'image_input_tokens', '"usage.prompt_tokens_details.image_tokens"'::jsonb, 'active'),
    ('openai_chat', 'audio_input_tokens', '"usage.prompt_tokens_details.audio_tokens"'::jsonb, 'active'),
    ('openai_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('openai_chat', 'cache_write_m', '"usage.cache_write_tokens"'::jsonb, 'active'),
    ('openai_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('openai_chat', 'audio_output_tokens', '"usage.completion_tokens_details.audio_tokens"'::jsonb, 'active'),
    ('openai_responses', 'text_input', '{"sources":[{"paths":["usage.input_tokens"],"sign":1},{"paths":["usage.input_tokens_details.cached_tokens"],"sign":-1},{"paths":["usage.cache_write_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_responses', 'cache_read', '"usage.input_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('openai_responses', 'cache_write_m', '{"sources":[{"paths":["usage.cache_write_tokens_details.ttl_30m_tokens","usage.cache_write_tokens"],"sign":1}]}'::jsonb, 'active'),
    ('openai_responses', 'cache_write_h', '"usage.cache_write_tokens_details.ttl_12h_tokens"'::jsonb, 'active'),
    ('openai_responses', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.reasoning_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_responses', 'reasoning_output', '"usage.output_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('openai_realtime', 'text_input', '{"sources":[{"paths":["usage.input_token_details.text_tokens"],"sign":1},{"paths":["usage.input_token_details.cached_tokens_details.text"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_realtime', 'audio_input_tokens', '{"sources":[{"paths":["usage.input_token_details.audio_tokens"],"sign":1},{"paths":["usage.input_token_details.cached_tokens_details.audio"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_realtime', 'image_input_tokens', '{"sources":[{"paths":["usage.input_token_details.image_tokens"],"sign":1},{"paths":["usage.input_token_details.cached_tokens_details.image"],"sign":-1}]}'::jsonb, 'active'),
    ('openai_realtime', 'cache_read', '"usage.input_token_details.cached_tokens"'::jsonb, 'active'),
    ('openai_realtime', 'text_output', '"usage.output_token_details.text_tokens"'::jsonb, 'active'),
    ('openai_realtime', 'audio_output_tokens', '"usage.output_token_details.audio_tokens"'::jsonb, 'active'),
    ('openai_images', 'text_input', '"usage.input_tokens_details.text_tokens"'::jsonb, 'active'),
    ('openai_images', 'image_input_tokens', '"usage.input_tokens_details.image_tokens"'::jsonb, 'active'),
    ('openai_images', 'image_output_tokens', '"usage.output_tokens"'::jsonb, 'active'),
    ('openai_audio', 'text_input', '{"sources":[{"paths":["usage.input_token_details.text_tokens"],"sign":1}]}'::jsonb, 'active'),
    ('openai_audio', 'audio_input_tokens', '"usage.input_token_details.audio_tokens"'::jsonb, 'active'),
    ('openai_audio', 'audio_input_seconds', '"usage.seconds"'::jsonb, 'active'),
    ('openai_audio', 'text_output', '"usage.output_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'text_input', '"usage.input_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.thinking_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('anthropic_messages', 'reasoning_output', '"usage.output_tokens_details.thinking_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'cache_read', '"usage.cache_read_input_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'cache_write_m', '{"sources":[{"paths":["usage.cache_creation.ephemeral_5m_input_tokens","usage.cache_creation_input_tokens"],"sign":1}]}'::jsonb, 'active'),
    ('anthropic_messages', 'cache_write_h', '"usage.cache_creation.ephemeral_1h_input_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'web_search', '"usage.server_tool_use.web_search_requests"'::jsonb, 'active'),
    ('gemini_generate_content', 'text_input', '{"sources":[{"array":{"agg":"sum","path":"usage.promptTokensDetails","value_field":"tokenCount","where":{"modality":"TEXT"}},"sign":1},{"array":{"agg":"sum","path":"usage.cacheTokensDetails","value_field":"tokenCount","where":{"modality":"TEXT"}},"sign":-1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'image_input_tokens', '{"sources":[{"array":{"agg":"sum","path":"usage.promptTokensDetails","value_field":"tokenCount","where":{"modality":"IMAGE"}},"sign":1},{"array":{"agg":"sum","path":"usage.cacheTokensDetails","value_field":"tokenCount","where":{"modality":"IMAGE"}},"sign":-1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'audio_input_tokens', '{"sources":[{"array":{"agg":"sum","path":"usage.promptTokensDetails","value_field":"tokenCount","where":{"modality":"AUDIO"}},"sign":1},{"array":{"agg":"sum","path":"usage.cacheTokensDetails","value_field":"tokenCount","where":{"modality":"AUDIO"}},"sign":-1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'video_input_tokens', '{"sources":[{"array":{"agg":"sum","path":"usage.promptTokensDetails","value_field":"tokenCount","where":{"modality":"VIDEO"}},"sign":1},{"array":{"agg":"sum","path":"usage.cacheTokensDetails","value_field":"tokenCount","where":{"modality":"VIDEO"}},"sign":-1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'cache_read', '{"sources":[{"array":{"agg":"sum","path":"usage.cacheTokensDetails","value_field":"tokenCount"},"sign":1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'text_output', '{"sources":[{"array":{"agg":"sum","path":"usage.candidatesTokensDetails","value_field":"tokenCount","where":{"modality":"TEXT"}},"sign":1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'image_output_tokens', '{"sources":[{"array":{"agg":"sum","path":"usage.candidatesTokensDetails","value_field":"tokenCount","where":{"modality":"IMAGE"}},"sign":1}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'reasoning_output', '"usage.thoughtsTokenCount"'::jsonb, 'active'),
    ('bedrock_converse', 'text_input', '{"sources":[{"paths":["usage.inputTokens"],"sign":1},{"paths":["usage.cacheReadInputTokens"],"sign":-1},{"array":{"agg":"sum","path":"usage.cacheDetails","value_field":"inputTokens"},"sign":-1}]}'::jsonb, 'active'),
    ('bedrock_converse', 'text_output', '"usage.outputTokens"'::jsonb, 'active'),
    ('bedrock_converse', 'cache_read', '"usage.cacheReadInputTokens"'::jsonb, 'active'),
    ('bedrock_converse', 'cache_write_m', '{"sources":[{"array":{"agg":"sum","path":"usage.cacheDetails","value_field":"inputTokens","where":{"ttl":"5m"}},"sign":1}]}'::jsonb, 'active'),
    ('bedrock_converse', 'cache_write_h', '{"sources":[{"array":{"agg":"sum","path":"usage.cacheDetails","value_field":"inputTokens","where":{"ttl":"1h"}},"sign":1}]}'::jsonb, 'active'),
    ('deepseek_chat', 'cache_read', '{"sources":[{"paths":["usage.prompt_cache_hit_tokens","usage.prompt_tokens_details.cached_tokens"],"sign":1}]}'::jsonb, 'active'),
    ('deepseek_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_cache_hit_tokens","usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('deepseek_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('deepseek_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('moonshot_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens","usage.input_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1},{"paths":["usage.prompt_tokens_details.cache_write_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('moonshot_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('moonshot_chat', 'cache_write_m', '"usage.prompt_tokens_details.cache_write_tokens"'::jsonb, 'active'),
    ('moonshot_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('moonshot_messages', 'text_input', '"usage.input_tokens"'::jsonb, 'active'),
    ('moonshot_messages', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.thinking_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('moonshot_messages', 'reasoning_output', '"usage.output_tokens_details.thinking_tokens"'::jsonb, 'active'),
    ('moonshot_messages', 'cache_read', '"usage.cache_read_input_tokens"'::jsonb, 'active'),
    ('moonshot_messages', 'cache_write_m', '{"sources":[{"paths":["usage.cache_creation.ephemeral_5m_input_tokens","usage.cache_creation_input_tokens"],"sign":1}]}'::jsonb, 'active'),
    ('moonshot_messages', 'cache_write_h', '"usage.cache_creation.ephemeral_1h_input_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'text_input', '"usage.input_tokens_details.text_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'image_input_tokens', '"usage.input_tokens_details.image_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'video_input_tokens', '"usage.input_tokens_details.video_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'text_output', '"usage.output_tokens_details.text_tokens"'::jsonb, 'active'),
    ('dashscope_chat', 'reasoning_output', '"usage.output_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('ark_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('ark_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('ark_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('ark_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('ark_chat', 'image_output_count', '"usage.generated_images"'::jsonb, 'active'),
    ('ark_chat', 'image_input_count', '"usage.input_images"'::jsonb, 'active'),
    ('ark_images', 'image_output_count', '"usage.generated_images"'::jsonb, 'active'),
    ('ark_images', 'image_input_count', '"usage.input_images"'::jsonb, 'active'),
    ('ark_video', 'video_output_seconds', '{"sources":[{"paths":["response.duration","request.duration"],"sign":1}]}'::jsonb, 'active'),
    ('ark_video', 'video_input_seconds', '"request.video_duration"'::jsonb, 'active'),
    ('zhipu_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('zhipu_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('zhipu_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('zhipu_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('minimax_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens","usage.input_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('minimax_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('minimax_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('minimax_messages', 'text_input', '"usage.input_tokens"'::jsonb, 'active'),
    ('minimax_messages', 'cache_read', '"usage.cache_read_input_tokens"'::jsonb, 'active'),
    ('minimax_messages', 'cache_write_m', '"usage.cache_creation_input_tokens"'::jsonb, 'active'),
    ('minimax_messages', 'text_output', '"usage.output_tokens"'::jsonb, 'active'),
    ('openrouter_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('openrouter_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('openrouter_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('openrouter_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active'),
    ('xai_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens_details.text_tokens","usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1}]}'::jsonb, 'active'),
    ('xai_chat', 'cache_read', '"usage.prompt_tokens_details.cached_tokens"'::jsonb, 'active'),
    ('xai_chat', 'text_output', '"usage.completion_tokens"'::jsonb, 'active'),
    ('xai_chat', 'reasoning_output', '"usage.completion_tokens_details.reasoning_tokens"'::jsonb, 'active')
ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO NOTHING;

-- ---------- 中文注释 ----------
COMMENT ON COLUMN public.route_targets.protocols IS '上游协议有序数组，非空且为协议白名单子集，默认 {openai_chat}；同一别名多条路由可声明不同协议集合，网关按入口匹配透传或取首个可用上游协议翻译';
COMMENT ON COLUMN public.channels.protocol_base_urls IS '按协议覆盖的渠道 Base URL JSON 对象：protocol_code -> http(s) URL（≤255）；空对象或缺键时回退 channels.base_url，不自动补 /v1';
COMMENT ON TABLE public.usage_mappings IS '用量映射：计量项到上游 usage 取值表达式的映射，作用域为协议模板（protocol_code）或模型别名覆盖（alias_id）（二选一）；解析优先级 alias 覆盖 > 协议模板';
COMMENT ON COLUMN public.usage_mappings.protocol_code IS '协议作用域，协议 code（20 项白名单，如 openai_chat/anthropic_messages）；与 alias_id 二选一，作为该协议的内置/默认用量映射模板';
COMMENT ON COLUMN public.usage_mappings.alias_id IS '模型别名作用域，外键关联 model_aliases.id；与 protocol_code 二选一，优先级高于协议模板';
