-- 0046_bill_reasoning_as_output.sql
-- 思考/推理 Token 统一按输出 Token 计费，不再默认拆分 reasoning_output：
-- 1. openai_chat / openai_responses / anthropic_messages：text_output 不再扣减 reasoning/thinking tokens
--    （仅保留音频/图片等独立计费模态的扣减或叠加）；
-- 2. gemini_generate_content：Gemini 官方 candidatesTokenCount 为候选输出、thoughtsTokenCount 为思考输出，
--    两者均按输出价格计费，text_output 改为 candidatesTokenCount + thoughtsTokenCount 后再扣减多模态输出明细；
-- 3. 删除 7 标准协议的默认 reasoning_output 映射行（alias_id IS NULL），别名覆盖映射和其他协议行保持不变；
-- 4. 可重复执行幂等；0001~0045 未改动。

INSERT INTO public.usage_mappings (protocol_code, item_code, config, status) VALUES
    ('openai_chat', 'text_output',
     '{"sources":[{"paths":["usage.completion_tokens"],"sign":1},{"paths":["usage.completion_tokens_details.audio_tokens"],"sign":-1,"optional":true}]}'::jsonb,
     'active'),
    ('openai_responses', 'text_output',
     '{"sources":[{"paths":["usage.output_tokens"],"sign":1},{"paths":["response.tool_usage.image_gen.output_tokens_details.text_tokens"],"sign":1,"optional":true}]}'::jsonb,
     'active'),
    ('anthropic_messages', 'text_output',
     '"usage.output_tokens"'::jsonb,
     'active'),
    ('gemini_generate_content', 'text_output',
     '{"sources":[{"paths":["usage.candidatesTokenCount"],"sign":1},{"paths":["usage.thoughtsTokenCount"],"sign":1,"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"IMAGE"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"AUDIO"},"value_field":"tokenCount","agg":"sum"},"optional":true},{"sign":-1,"array":{"path":"usage.candidatesTokensDetails","where":{"modality":"VIDEO"},"value_field":"tokenCount","agg":"sum"},"optional":true}]}'::jsonb,
     'active')
ON CONFLICT (protocol_code, item_code) WHERE protocol_code IS NOT NULL DO UPDATE
SET config = EXCLUDED.config, status = EXCLUDED.status, updated_at = now();

DELETE FROM public.usage_mappings
WHERE alias_id IS NULL
  AND item_code = 'reasoning_output'
  AND protocol_code IN (
      'openai_chat',
      'openai_responses',
      'anthropic_messages',
      'gemini_generate_content'
  );
