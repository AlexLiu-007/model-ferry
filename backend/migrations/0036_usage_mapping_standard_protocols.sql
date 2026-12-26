-- 0036_usage_mapping_standard_protocols.sql
-- REQ-048：用量映射模板收口为 7 个官方标准协议（openai_chat/openai_responses/anthropic_messages/
-- gemini_generate_content/bedrock_converse/openai_images/openai_audio），并新增 video_output_tokens 计量项。
-- 1. billing_items 新增 video_output_tokens（ON CONFLICT DO NOTHING，幂等）；
-- 2. 删除 usage_mappings 中 alias_id IS NULL 且 protocol_code 非 7 标准协议的厂商模板行；
-- 3. 重置 7 标准协议模板行为内置完整矩阵（先删后插，与 backend templates.rs 一致；支持 optional 语义）；
-- 4. alias_id 非空的模型别名覆盖映射保留不动；重复执行结果一致（幂等）。
-- 0001~0035 未改动。

-- ---------- 新增计费项：视频输出 token ----------
INSERT INTO public.billing_items (code, name, unit, category, description, status)
VALUES (
    'video_output_tokens',
    '视频输出',
    'token',
    'output',
    '多模态视频输出 token',
    'active'
)
ON CONFLICT (code) DO NOTHING;

-- ---------- 清理非 7 标准协议的协议模板行（alias 覆盖保留） ----------
DELETE FROM public.usage_mappings
WHERE alias_id IS NULL
  AND (
      protocol_code IS NULL
      OR protocol_code NOT IN (
          'openai_chat',
          'openai_responses',
          'anthropic_messages',
          'gemini_generate_content',
          'bedrock_converse',
          'openai_images',
          'openai_audio'
      )
  );

-- ---------- 重置 7 标准协议模板为内置完整矩阵 ----------
DELETE FROM public.usage_mappings
WHERE alias_id IS NULL
  AND protocol_code IN (
      'openai_chat',
      'openai_responses',
      'anthropic_messages',
      'gemini_generate_content',
      'bedrock_converse',
      'openai_images',
      'openai_audio'
  );

INSERT INTO public.usage_mappings (protocol_code, item_code, config, status) VALUES
    -- openai_chat
    ('openai_chat', 'text_input', '{"sources":[{"paths":["usage.prompt_tokens"],"sign":1},{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":-1,"optional":true},{"paths":["usage.prompt_tokens_details.image_tokens"],"sign":-1,"optional":true},{"paths":["usage.prompt_tokens_details.audio_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('openai_chat', 'text_output', '{"sources":[{"paths":["usage.completion_tokens"],"sign":1},{"paths":["usage.completion_tokens_details.reasoning_tokens"],"sign":-1,"optional":true},{"paths":["usage.completion_tokens_details.audio_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('openai_chat', 'image_input_tokens', '{"sources":[{"paths":["usage.prompt_tokens_details.image_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'audio_input_tokens', '{"sources":[{"paths":["usage.prompt_tokens_details.audio_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'cache_read', '{"sources":[{"paths":["usage.prompt_tokens_details.cached_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'reasoning_output', '{"sources":[{"paths":["usage.completion_tokens_details.reasoning_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'audio_output_tokens', '{"sources":[{"paths":["usage.completion_tokens_details.audio_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_chat', 'request', '{"constant":1}'::jsonb, 'active'),

    -- openai_responses
    ('openai_responses', 'text_input', '{"sources":[{"paths":["usage.input_tokens"],"sign":1},{"paths":["usage.input_tokens_details.cached_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('openai_responses', 'cache_read', '{"sources":[{"paths":["usage.input_tokens_details.cached_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.reasoning_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('openai_responses', 'reasoning_output', '{"sources":[{"paths":["usage.output_tokens_details.reasoning_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'web_search', '{"sources":[{"paths":["usage.server_tool_use.web_search_requests"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_responses', 'request', '{"constant":1}'::jsonb, 'active'),

    -- anthropic_messages
    ('anthropic_messages', 'text_input', '"usage.input_tokens"'::jsonb, 'active'),
    ('anthropic_messages', 'text_output', '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["usage.output_tokens_details.thinking_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('anthropic_messages', 'reasoning_output', '{"sources":[{"paths":["usage.output_tokens_details.thinking_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('anthropic_messages', 'cache_read', '{"sources":[{"paths":["usage.cache_read_input_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('anthropic_messages', 'cache_write_m', '{"sources":[{"paths":["usage.cache_creation.ephemeral_5m_input_tokens","usage.cache_creation_input_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('anthropic_messages', 'cache_write_h', '{"sources":[{"paths":["usage.cache_creation.ephemeral_1h_input_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('anthropic_messages', 'web_search', '{"sources":[{"paths":["usage.server_tool_use.web_search_requests"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('anthropic_messages', 'request', '{"constant":1}'::jsonb, 'active'),

    -- gemini_generate_content
    ('gemini_generate_content', 'text_input', '{"sources":[{"paths":["usage.promptTokenCount"],"sign":1},{"paths":["usage.cachedContentTokenCount"],"sign":-1,"optional":true},{"sign":-1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"},"optional":true}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'image_input_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"}},{"sign":-1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"},"optional":true}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'audio_input_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"}},{"sign":-1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"},"optional":true}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'video_input_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.promptTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"}},{"sign":-1,"array":{"path":"usage.cacheTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"},"optional":true}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'cache_read', '{"sources":[{"paths":["usage.cachedContentTokenCount"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'text_output', '{"sources":[{"paths":["usage.candidatesTokenCount"],"sign":1},{"paths":["usage.thoughtsTokenCount"],"sign":-1,"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"},"optional":true}]}'::jsonb, 'active'),
    ('gemini_generate_content', 'image_output_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"}}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'audio_output_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"}}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'video_output_tokens', '{"sources":[{"sign":1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"}}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'reasoning_output', '{"sources":[{"paths":["usage.thoughtsTokenCount"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('gemini_generate_content', 'request', '{"constant":1}'::jsonb, 'active'),

    -- bedrock_converse
    ('bedrock_converse', 'text_input', '{"sources":[{"paths":["usage.inputTokens"],"sign":1},{"paths":["usage.cacheReadInputTokens"],"sign":-1,"optional":true},{"paths":["usage.cacheWriteInputTokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('bedrock_converse', 'text_output', '"usage.outputTokens"'::jsonb, 'active'),
    ('bedrock_converse', 'cache_read', '{"sources":[{"paths":["usage.cacheReadInputTokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('bedrock_converse', 'cache_write_m', '{"sources":[{"sign":1,"array":{"path":"usage.cacheDetails","where":{"ttl":"5m"},"value_field":"inputTokens","agg":"sum"}}],"optional":true}'::jsonb, 'active'),
    ('bedrock_converse', 'cache_write_h', '{"sources":[{"sign":1,"array":{"path":"usage.cacheDetails","where":{"ttl":"1h"},"value_field":"inputTokens","agg":"sum"}}],"optional":true}'::jsonb, 'active'),
    ('bedrock_converse', 'request', '{"constant":1}'::jsonb, 'active'),

    -- openai_images
    ('openai_images', 'text_input', '{"sources":[{"paths":["usage.input_tokens"],"sign":1},{"paths":["usage.input_tokens_details.image_tokens"],"sign":-1,"optional":true}]}'::jsonb, 'active'),
    ('openai_images', 'image_input_tokens', '{"sources":[{"paths":["usage.input_tokens_details.image_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_images', 'image_output_tokens', '{"sources":[{"paths":["usage.output_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_images', 'image_output_count', '{"sources":[{"sign":1,"array":{"path":"response.data","agg":"count"}}],"optional":true}'::jsonb, 'active'),
    ('openai_images', 'request', '{"constant":1}'::jsonb, 'active'),

    -- openai_audio
    ('openai_audio', 'text_input', '{"sources":[{"paths":["usage.input_token_details.text_tokens"],"sign":1,"optional":true},{"paths":["usage.input_token_details.text_tokens","usage.input_tokens"],"sign":1},{"paths":["usage.input_token_details.text_tokens","usage.input_token_details.audio_tokens"],"sign":-1,"optional":true}],"clamp_min":0}'::jsonb, 'active'),
    ('openai_audio', 'audio_input_tokens', '{"sources":[{"paths":["usage.input_token_details.audio_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_audio', 'audio_input_seconds', '{"sources":[{"paths":["usage.seconds"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_audio', 'text_output', '"usage.output_tokens"'::jsonb, 'active'),
    ('openai_audio', 'audio_output_tokens', '{"sources":[{"paths":["usage.output_token_details.audio_tokens"],"sign":1}],"optional":true}'::jsonb, 'active'),
    ('openai_audio', 'request', '{"constant":1}'::jsonb, 'active')
ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO UPDATE
SET config = EXCLUDED.config, status = EXCLUDED.status, updated_at = now();
