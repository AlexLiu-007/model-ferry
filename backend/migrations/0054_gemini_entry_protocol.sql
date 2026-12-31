-- 0054_gemini_entry_protocol.sql
-- 模型对外入口协议白名单新增 gemini_generate_content（Gemini generateContent 原生入口）。
-- 默认值仍为 openai_chat/openai_responses/anthropic_messages 三协议，Gemini 入口由管理端显式勾选启用。
-- 幂等：DROP CONSTRAINT IF EXISTS + ADD CONSTRAINT，可重复执行；0001~0053 未改动。

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_entry_protocols_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_entry_protocols_check CHECK (
        cardinality(entry_protocols) > 0
        AND array_position(entry_protocols, NULL) IS NULL
        AND entry_protocols <@ ARRAY['openai_chat', 'openai_responses', 'anthropic_messages', 'gemini_generate_content']::text[]
    );

COMMENT ON COLUMN public.model_aliases.entry_protocols IS '模型对外支持的入口协议集合 text[]：非空、不允许重复（应用层校验），取值 openai_chat/openai_responses/anthropic_messages/gemini_generate_content，默认三协议全开（Gemini 原生入口需显式启用）';
