-- 0040_preset_mapping_completeness.sql
-- REQ-055：预置计费项 × 7 标准协议用量映射完整化（官方字段全覆盖）：
-- 1. openai_responses：web_search 改为官方 response.tool_usage.web_search.num_requests（保留 usage 回退），
--    新增 image_input_tokens / image_output_tokens / image_output_count，text_input/text_output 叠加 image_gen 文本 token；
-- 2. openai_chat：新增 web_search（usage.server_tool_use 回退 response.tool_usage）；
-- 3. gemini_generate_content：新增 web_search（response.candidates[0].groundingMetadata.webSearchQueries 数组计数）；
-- 4. openai_images：image_output_tokens 优先 output_tokens_details.image_tokens 回退 output_tokens，新增 text_output；
-- 5. openai_audio：text_input/text_output 全 optional（duration 无 token 字段按 0 不记 mapping_miss），
--    text_output 优先 output_token_details.text_tokens，否则 output_tokens - audio_tokens。
-- 仅 upsert 协议模板行（alias_id IS NULL），其它协议/行与 alias_id 非空的模型别名覆盖映射保持不变；
-- 可重复执行幂等；0001~0039 未改动。

INSERT INTO public.usage_mappings (protocol_code, item_code, config, status) VALUES
    -- openai_chat
    ('openai_chat', 'web_search', '{"sources":[{"paths":["usage.server_tool_use.web_search_requests","response.tool_usage.web_search.num_requests"],"sign":1}],"optional":true}'::jsonb, 'active'),

    -- openai_responses
    ('openai_responses', 'text_input', '{"sources":[{"paths":["usage.input_tokens"],"sign":1},{"paths":["usage.input_tokens_details.cached_tokens"],"sign":-1,"optional":true},{"paths":["usage.input_tokens_details.cache_write_tokens"],"sign":-1,"optional":true},{"paths":["response.tool_usage.image_gen.input_tokens_details.text_tokens"],"sign":1,"optional":true}]}'::jsonb, 'active'),
    ('openai_responses', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.reasoning_tokens"],"sign":-1,"optional":true},{"paths":["response.tool_usage.image_gen.output_tokens_details.text_tokens"],"sign":1,"optional":true}]}'::jsonb, 'active'),
    ('openai_responses', 'image_input_tokens', '{"sources":[{"paths":["response.tool_usage.image_gen.input_tokens_details.image_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'image_output_tokens', '{"sources":[{"paths":["response.tool_usage.image_gen.output_tokens_details.image_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'image_output_count', '{"sources":[{"sign":1,"array":{"path":"response.output","where":{"type":"image_generation_call"},"agg":"count"}}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'web_search', '{"sources":[{"paths":["response.tool_usage.web_search.num_requests","usage.server_tool_use.web_search_requests"],"sign":1}],"optional":true}'::jsonb, 'active'),

    -- gemini_generate_content
    ('gemini_generate_content', 'web_search', '{"sources":[{"sign":1,"array":{"path":"response.candidates[0].groundingMetadata.webSearchQueries","agg":"count"}}],"optional":true}'::jsonb, 'active'),

    -- openai_images
    ('openai_images', 'image_output_tokens', '{"sources":[{"paths":["usage.output_tokens_details.image_tokens","usage.output_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_images', 'text_output', '{"sources":[{"paths":["usage.output_tokens_details.text_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),

    -- openai_audio
    ('openai_audio', 'text_input', '{"sources":[{"paths":["usage.input_token_details.text_tokens"],"sign":1,"optional":true},{"paths":["usage.input_token_details.text_tokens","usage.input_tokens"],"sign":1,"optional":true},{"paths":["usage.input_token_details.text_tokens","usage.input_token_details.audio_tokens"],"sign":-1,"optional":true}],"optional":true,"clamp_min":0}'::jsonb, 'active'),
    ('openai_audio', 'text_output', '{"sources":[{"paths":["usage.output_token_details.text_tokens"],"sign":1,"optional":true},{"paths":["usage.output_token_details.text_tokens","usage.output_tokens"],"sign":1,"optional":true},{"paths":["usage.output_token_details.text_tokens","usage.output_token_details.audio_tokens"],"sign":-1,"optional":true}],"optional":true,"clamp_min":0}'::jsonb, 'active')
ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO UPDATE
SET config = EXCLUDED.config, status = EXCLUDED.status, updated_at = now();
