ALTER TABLE public.providers
    ADD COLUMN auth_type text NOT NULL DEFAULT 'none'
        CHECK (auth_type IN ('none', 'bearer', 'api_key_header', 'query')),
    ADD COLUMN auth_header_name text,
    ADD COLUMN auth_value_prefix text,
    ADD COLUMN auth_query_name text,
    ADD COLUMN extra_headers jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN extra_query jsonb NOT NULL DEFAULT '[]'::jsonb;

ALTER TABLE public.channels
    ADD COLUMN auth_type text NOT NULL DEFAULT 'none'
        CHECK (auth_type IN ('none', 'bearer', 'api_key_header', 'query')),
    ADD COLUMN auth_header_name text,
    ADD COLUMN auth_value_prefix text,
    ADD COLUMN auth_query_name text,
    ADD COLUMN extra_headers jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN extra_query jsonb NOT NULL DEFAULT '[]'::jsonb;

COMMENT ON COLUMN public.providers.auth_type IS '供应商默认认证类型枚举：none 无认证、bearer Bearer 头、api_key_header API Key 头、query 查询参数，默认 none';
COMMENT ON COLUMN public.providers.auth_header_name IS '供应商默认认证请求头名称，如 Authorization 或 x-api-key；auth_type 为 bearer/api_key_header 时必填，可为空';
COMMENT ON COLUMN public.providers.auth_value_prefix IS '供应商默认认证值前缀，如 "Bearer "；最多 64 个字符且不含 CR/LF，可为空';
COMMENT ON COLUMN public.providers.auth_query_name IS '供应商默认认证查询参数名，auth_type 为 query 时必填；最多 64 个字符且不含 &、=、# 与控制字符，可为空';
COMMENT ON COLUMN public.providers.extra_headers IS '供应商默认额外请求头数组，形如 [{"name":"anthropic-version","value":"2023-06-01"}]，最多 20 项，默认空数组';
COMMENT ON COLUMN public.providers.extra_query IS '供应商默认额外查询参数数组，形如 [{"name":"api-version","value":"2024-02-01"}]，最多 20 项，默认空数组';

COMMENT ON COLUMN public.channels.auth_type IS '渠道认证类型枚举：none 无认证、bearer Bearer 头、api_key_header API Key 头、query 查询参数，默认 none；创建时从供应商模板复制为完整快照';
COMMENT ON COLUMN public.channels.auth_header_name IS '渠道认证请求头名称，如 Authorization 或 x-api-key；auth_type 为 bearer/api_key_header 时必填，可为空；后续独立维护，不随供应商变化';
COMMENT ON COLUMN public.channels.auth_value_prefix IS '渠道认证值前缀，如 "Bearer "；最多 64 个字符且不含 CR/LF，可为空';
COMMENT ON COLUMN public.channels.auth_query_name IS '渠道认证查询参数名，auth_type 为 query 时必填；最多 64 个字符且不含 &、=、# 与控制字符，可为空';
COMMENT ON COLUMN public.channels.extra_headers IS '渠道额外请求头数组，形如 [{"name":"anthropic-version","value":"2023-06-01"}]，最多 20 项，默认空数组';
COMMENT ON COLUMN public.channels.extra_query IS '渠道额外查询参数数组，形如 [{"name":"api-version","value":"2024-02-01"}]，最多 20 项，默认空数组';
