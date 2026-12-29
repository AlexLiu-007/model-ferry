-- 0049_usage_client_meta.sql
-- 调用日志记录客户端来源信息：user-agent 与来源 IP（仅请求详情展示）。
-- 历史数据保持空字符串；新请求由网关从 user-agent 请求头与 TCP peer/可信代理转发头解析写入 usage 事件。
-- 迁移可重复执行（幂等）：ADD COLUMN IF NOT EXISTS。

ALTER TABLE public.usage_requests
    ADD COLUMN IF NOT EXISTS client_ip text NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS user_agent text NOT NULL DEFAULT '';

COMMENT ON COLUMN public.usage_requests.client_ip IS '客户端来源 IP 快照（已按可信代理规则解析，IPv4/IPv6 文本），历史数据或未知为空字符串';
COMMENT ON COLUMN public.usage_requests.user_agent IS '客户端请求 User-Agent 快照（去控制字符并截断 512 字符），历史数据或缺失为空字符串';
