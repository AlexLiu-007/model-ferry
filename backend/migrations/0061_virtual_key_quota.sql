-- 0061: API Key 月度 Token 软配额（用于 80% 预警；不改变网关实时转发逻辑）
CREATE TABLE IF NOT EXISTS public.virtual_key_quotas (
    key_id uuid PRIMARY KEY REFERENCES public.virtual_keys(id) ON DELETE CASCADE,
    monthly_token_limit bigint NOT NULL CONSTRAINT virtual_key_quotas_limit_positive CHECK (monthly_token_limit > 0),
    updated_at timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE public.virtual_key_quotas IS 'API Key 月度 Token 软配额配置；达到 80% 时生成站内配额预警';
COMMENT ON COLUMN public.virtual_key_quotas.monthly_token_limit IS '自然月 Token 软配额上限（仅预警，不阻断请求）';

-- 模型灰度路由：标记同优先级权重分流中的灰度目标（实际流量比例仍由 priority/weight 决定）
ALTER TABLE public.route_targets
    ADD COLUMN IF NOT EXISTS is_canary boolean NOT NULL DEFAULT false;
COMMENT ON COLUMN public.route_targets.is_canary IS '灰度路由目标标记；同优先级内仍按 weight 加权分流，供管理端识别和灰度发布使用';
