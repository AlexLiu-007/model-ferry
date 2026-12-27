-- 0041_multi_protocol_entry.sql
-- REQ-041：多协议入口配置与用量协议快照
-- 1. model_aliases 新增 entry_protocols text[]（模型对外支持的入口协议集合，默认三种入口全开：
--    openai_chat / openai_responses / anthropic_messages；非空、无 NULL、子集白名单，重复值由应用层校验）；
-- 2. usage_requests 与 usage_request_items 各新增 entry_protocol、protocol（入口协议与上游协议快照，默认空字符串）；
-- 3. usage_requests 增加 (protocol, created_at DESC) 与 (entry_protocol, created_at DESC) 查询索引；
-- 4. 既有模型别名自动获得默认三协议；model_aliases 的 config_revisions 触发器沿用 0014 已创建的
--    trg_model_aliases_config_revision（按行 id 写配置版本，不依赖新增列）；
-- 迁移可重复执行（幂等）：ADD COLUMN IF NOT EXISTS / DROP CONSTRAINT IF EXISTS + ADD / CREATE INDEX IF NOT EXISTS。
-- 0001~0040 未改动。

-- ---------- model_aliases.entry_protocols ----------
ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS entry_protocols text[] NOT NULL
        DEFAULT ARRAY['openai_chat', 'openai_responses', 'anthropic_messages']::text[];

ALTER TABLE public.model_aliases
    DROP CONSTRAINT IF EXISTS model_aliases_entry_protocols_check;
ALTER TABLE public.model_aliases
    ADD CONSTRAINT model_aliases_entry_protocols_check CHECK (
        cardinality(entry_protocols) > 0
        AND array_position(entry_protocols, NULL) IS NULL
        AND entry_protocols <@ ARRAY['openai_chat', 'openai_responses', 'anthropic_messages']::text[]
    );

-- ---------- usage 协议快照列 ----------
ALTER TABLE public.usage_requests
    ADD COLUMN IF NOT EXISTS entry_protocol text NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS protocol text NOT NULL DEFAULT '';

ALTER TABLE public.usage_request_items
    ADD COLUMN IF NOT EXISTS entry_protocol text NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS protocol text NOT NULL DEFAULT '';

CREATE INDEX IF NOT EXISTS usage_requests_protocol_created_idx
    ON public.usage_requests (protocol, created_at DESC);
CREATE INDEX IF NOT EXISTS usage_requests_entry_protocol_created_idx
    ON public.usage_requests (entry_protocol, created_at DESC);

-- ---------- 中文注释 ----------
COMMENT ON COLUMN public.model_aliases.entry_protocols IS '模型对外支持的入口协议集合 text[]：非空、不允许重复（应用层校验），取值 openai_chat/openai_responses/anthropic_messages，默认三协议全开';
COMMENT ON COLUMN public.usage_requests.entry_protocol IS '客户端请求入口协议快照（openai_chat/openai_responses/anthropic_messages），历史数据或未分类为空字符串';
COMMENT ON COLUMN public.usage_requests.protocol IS '实际命中的上游协议快照（如 openai_chat/openai_responses/anthropic_messages 或厂商协议），历史数据或未分类为空字符串';
COMMENT ON COLUMN public.usage_request_items.entry_protocol IS '扣费明细对应的客户端入口协议快照，历史数据或未分类为空字符串';
COMMENT ON COLUMN public.usage_request_items.protocol IS '扣费明细对应的实际上游协议快照，历史数据或未分类为空字符串';
