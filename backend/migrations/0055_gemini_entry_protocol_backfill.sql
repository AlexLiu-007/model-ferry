-- 0055_gemini_entry_protocol_backfill.sql
-- 1. 既有模型别名 entry_protocols 追加 gemini_generate_content（保留原有顺序，已有则跳过）；
-- 2. 列默认值更新为四协议全开（openai_chat/openai_responses/anthropic_messages/gemini_generate_content）；
-- 3. 同步中文 COMMENT。
-- 幂等：WHERE NOT ... = ANY 避免重复追加；ALTER COLUMN SET DEFAULT 可重复执行；0001~0054 未改动。

UPDATE public.model_aliases
SET entry_protocols = array_append(entry_protocols, 'gemini_generate_content')
WHERE NOT ('gemini_generate_content' = ANY (entry_protocols));

ALTER TABLE public.model_aliases
    ALTER COLUMN entry_protocols SET DEFAULT ARRAY['openai_chat', 'openai_responses', 'anthropic_messages', 'gemini_generate_content']::text[];

COMMENT ON COLUMN public.model_aliases.entry_protocols IS '模型对外支持的入口协议集合 text[]：非空、不允许重复（应用层校验），取值 openai_chat/openai_responses/anthropic_messages/gemini_generate_content，默认四协议全开';
