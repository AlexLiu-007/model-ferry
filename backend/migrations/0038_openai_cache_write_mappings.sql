-- 0038_openai_cache_write_mappings.sql
-- REQ-051：为 7 标准协议模板中的 openai_chat / openai_responses 补齐缓存写入映射，
-- 并在 text_input 中扣减 cache_write_tokens 避免与 cache_write 重复计费：
-- 1. 更新 openai_chat/openai_responses 的 text_input（新增 optional 减项 cache_write_tokens）；
-- 2. upsert 两协议的 cache_write_m / cache_write_h 行（optional，缺失按 0 计且不报 mapping_miss）；
--    其中 openai_responses 的 cache_write_m 优先 ttl_30m_tokens，缺失回退 cache_write_tokens 总数；
-- 3. 仅改 openai_chat/openai_responses 的协议模板行（alias_id IS NULL），其它标准协议与
--    alias_id 非空的模型别名覆盖映射不受影响；
-- 4. 可重复执行幂等（UPDATE + ON CONFLICT DO UPDATE）；0001~0037 未改动。

-- ---------- 更新 text_input：扣减 cache_write_tokens ----------
UPDATE public.usage_mappings
SET config = '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1,"optional":true},{"paths":["usage.prompt_tokens_details.image_tokens"],"sign":-1,"optional":true},{"paths":["usage.prompt_tokens_details.audio_tokens"],"sign":-1,"optional":true},{"paths":["usage.prompt_tokens_details.cache_write_tokens"],"sign":-1,"optional":true}]}'::jsonb,
    updated_at = now()
WHERE protocol_code = 'openai_chat'
  AND item_code = 'text_input'
  AND alias_id IS NULL;

UPDATE public.usage_mappings
SET config = '{"sources":[{"paths":["usage.input_tokens"],"sign":1},{"paths":["usage.input_tokens_details.cached_tokens"],"sign":-1,"optional":true},{"paths":["usage.input_tokens_details.cache_write_tokens"],"sign":-1,"optional":true}]}'::jsonb,
    updated_at = now()
WHERE protocol_code = 'openai_responses'
  AND item_code = 'text_input'
  AND alias_id IS NULL;

-- ---------- upsert openai_chat / openai_responses 的 cache_write_m / cache_write_h ----------
INSERT INTO public.usage_mappings (protocol_code, item_code, config, status) VALUES
    -- openai_chat：官方当前仅总数字段；cache_write_h 为兼容位，缺失按 0 计
    ('openai_chat', 'cache_write_m', '{"sources":[{"paths":["usage.prompt_tokens_details.cache_write_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'cache_write_h', '{"sources":[{"paths":["usage.prompt_tokens_details.cache_write_tokens_details.ttl_12h_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),

    -- openai_responses：cache_write_m 优先 ttl_30m_tokens，缺失回退 cache_write_tokens 总数
    ('openai_responses', 'cache_write_m', '{"sources":[{"paths":["usage.input_tokens_details.cache_write_tokens_details.ttl_30m_tokens","usage.input_tokens_details.cache_write_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'cache_write_h', '{"sources":[{"paths":["usage.input_tokens_details.cache_write_tokens_details.ttl_12h_tokens"],"sign":1}],"optional":true}'::jsonb, 'active')
ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO UPDATE
SET config = EXCLUDED.config, status = EXCLUDED.status, updated_at = now();
