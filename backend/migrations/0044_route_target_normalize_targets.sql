-- 0044_route_target_normalize_targets.sql
-- REQ-059：路由目标新增归一化目标上游协议映射 normalize_targets jsonb：
--   { "<入口协议>": "<目标上游协议>" }，仅记录入口协议不在该路由 protocols 中、
--   需要归一化为指定上游协议的映射（如 {"anthropic_messages":"openai_responses"}）；
--   目标上游协议必须属于该路由的 protocols，应用层校验入口协议白名单与目标协议归属。
-- 迁移可重复执行（幂等）：ADD COLUMN IF NOT EXISTS / DROP CONSTRAINT IF EXISTS + ADD；
-- 0001~0043 未改动。

ALTER TABLE public.route_targets
    ADD COLUMN IF NOT EXISTS normalize_targets jsonb NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE public.route_targets
    DROP CONSTRAINT IF EXISTS route_targets_normalize_targets_object_check;
ALTER TABLE public.route_targets
    ADD CONSTRAINT route_targets_normalize_targets_object_check CHECK (
        jsonb_typeof(normalize_targets) = 'object'
    );

COMMENT ON COLUMN public.route_targets.normalize_targets IS '路由目标归一化目标上游协议映射 jsonb：{入口协议: 目标上游协议}，仅记录需要归一化的入口协议（openai_chat/openai_responses/anthropic_messages），目标协议须属于该路由 protocols；默认空对象 {}';
