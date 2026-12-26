-- REQ-039: 模型别名绑定归属方供应商；渠道独立于供应商；移除供应商认证配置
-- 1. model_aliases 增加 provider_id（可空兼容历史），按 owned_by 匹配供应商 code 优先、再 name 回填；
-- 2. providers 删除认证配置列；
-- 3. channels 删除 provider_id 及按供应商的唯一索引，改为非唯一 lower(name) 索引，允许同名渠道。

ALTER TABLE public.model_aliases
    ADD COLUMN IF NOT EXISTS provider_id uuid REFERENCES public.providers(id);

CREATE INDEX IF NOT EXISTS model_aliases_provider_idx
    ON public.model_aliases (provider_id);

UPDATE public.model_aliases a
SET provider_id = p.id
FROM public.providers p
WHERE a.provider_id IS NULL
  AND lower(a.owned_by) = lower(p.code);

UPDATE public.model_aliases a
SET provider_id = p.id
FROM public.providers p
WHERE a.provider_id IS NULL
  AND lower(a.owned_by) = lower(p.name);

COMMENT ON COLUMN public.model_aliases.provider_id IS '模型归属方供应商，外键关联 providers.id；新建必填，历史数据未匹配时可为空；供应商被模型别名引用时禁止删除';

ALTER TABLE public.providers
    DROP COLUMN IF EXISTS auth_type,
    DROP COLUMN IF EXISTS auth_header_name,
    DROP COLUMN IF EXISTS auth_value_prefix,
    DROP COLUMN IF EXISTS extra_headers;

DROP INDEX IF EXISTS public.channels_provider_name_key;
DROP INDEX IF EXISTS public.channels_provider_idx;

ALTER TABLE public.channels
    DROP COLUMN IF EXISTS provider_id;

CREATE INDEX IF NOT EXISTS channels_name_lower_idx
    ON public.channels (lower(name));

COMMENT ON TABLE public.providers IS '上游模型供应商（模型归属方）目录，管理端维护；被模型别名引用时禁止删除';
COMMENT ON TABLE public.channels IS '上游接入渠道，独立于供应商，保存接入地址、权重、认证配置与启停状态；有密钥时禁止删除';
COMMENT ON COLUMN public.channels.name IS '渠道名称，1~64 个字符；允许重名，按小写形式建非唯一索引用于查询';
COMMENT ON COLUMN public.channels.auth_type IS '渠道认证类型枚举：none 无认证、bearer Bearer 认证头、api_key_header API Key 头，默认 bearer';
COMMENT ON COLUMN public.channels.auth_header_name IS '渠道认证请求头名称，如 Authorization 或 x-api-key；auth_type 为 bearer/api_key_header 时必填，默认 Authorization，可为空';
COMMENT ON TABLE public.model_aliases IS '对外模型别名，运营维护；绑定模型归属方供应商；被路由目标或价格引用时禁止删除';
COMMENT ON COLUMN public.model_aliases.owned_by IS '模型归属方展示名，自动取所绑定供应商名称（providers.name），最多 64 个字符，默认空字符串';
