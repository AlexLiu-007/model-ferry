-- 0039_route_targets_drop_transform_capabilities.sql
-- REQ-052：路由目标移除 transform / capabilities 配置
-- 1. 删除 route_targets.transform（变换方式改由网关按入口协议与路由 policies/protocols 自动推导：
--    入口协议 ∈ route.protocols → passthrough；否则取首个已实现上游协议翻译）；
-- 2. 删除 route_targets.capabilities（能力由模型级能力字段决定，路由目标不再保存覆盖）；
-- 3. 更新 route_targets 表 COMMENT；
-- 4. 同一模型版本仍可保存多条路由目标（不同渠道/优先级/权重），按 priority 升序、同优先级 weight 加权 fallback；
-- 5. config_revisions 触发器 mf_bump_config_revision() 通过 to_jsonb(NEW/OLD)->'id' 取行标识，不依赖被删列。
-- 迁移可重复执行（幂等）：DROP COLUMN IF EXISTS + COMMENT；0001~0038 未改动。

-- ---------- 删除两列（幂等） ----------
ALTER TABLE public.route_targets
    DROP COLUMN IF EXISTS transform;
ALTER TABLE public.route_targets
    DROP COLUMN IF EXISTS capabilities;

-- ---------- 中文注释更新 ----------
COMMENT ON TABLE public.route_targets IS
    '模型版本的路由目标，保存渠道、上游模型名与优先级/权重/上游协议集合；变换方式由网关按入口协议与路由 protocols 自动推导（入口协议在 protocols 中则透传，否则取首个已实现上游协议翻译），能力由模型级能力字段决定；同一版本可配置多条不同渠道路由目标，按 priority 升序、同优先级 weight 加权并失败 fallback；按版本隔离，网关仅使用 active 版本路由';
