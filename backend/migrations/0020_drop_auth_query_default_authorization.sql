-- REQ-027: 认证配置默认 Authorization / 移除 Query 认证

UPDATE public.providers
SET auth_type = 'none', auth_header_name = NULL, auth_value_prefix = NULL
WHERE auth_type = 'query';

UPDATE public.channels
SET auth_type = 'none', auth_header_name = NULL, auth_value_prefix = NULL
WHERE auth_type = 'query';

ALTER TABLE public.providers
    DROP COLUMN auth_query_name,
    DROP COLUMN extra_query,
    DROP CONSTRAINT providers_auth_type_check,
    ADD CONSTRAINT providers_auth_type_check
        CHECK (auth_type IN ('none', 'bearer', 'api_key_header')),
    ALTER COLUMN auth_type SET DEFAULT 'bearer',
    ALTER COLUMN auth_header_name SET DEFAULT 'Authorization',
    ALTER COLUMN auth_value_prefix SET DEFAULT 'Bearer ';

ALTER TABLE public.channels
    DROP COLUMN auth_query_name,
    DROP COLUMN extra_query,
    DROP CONSTRAINT channels_auth_type_check,
    ADD CONSTRAINT channels_auth_type_check
        CHECK (auth_type IN ('none', 'bearer', 'api_key_header')),
    ALTER COLUMN auth_type SET DEFAULT 'bearer',
    ALTER COLUMN auth_header_name SET DEFAULT 'Authorization',
    ALTER COLUMN auth_value_prefix SET DEFAULT 'Bearer ';

UPDATE public.providers
SET auth_header_name = 'Authorization',
    auth_value_prefix = COALESCE(NULLIF(btrim(auth_value_prefix), ''), 'Bearer ')
WHERE auth_type = 'bearer'
  AND (auth_header_name IS NULL OR btrim(auth_header_name) = '');

UPDATE public.channels
SET auth_header_name = 'Authorization',
    auth_value_prefix = COALESCE(NULLIF(btrim(auth_value_prefix), ''), 'Bearer ')
WHERE auth_type = 'bearer'
  AND (auth_header_name IS NULL OR btrim(auth_header_name) = '');

COMMENT ON COLUMN public.providers.auth_type IS '供应商默认认证类型枚举：none 无认证、bearer Bearer 认证头、api_key_header API Key 头，默认 bearer';
COMMENT ON COLUMN public.providers.auth_header_name IS '供应商默认认证请求头名称，如 Authorization 或 x-api-key；auth_type 为 bearer/api_key_header 时必填，默认 Authorization，可为空';
COMMENT ON COLUMN public.providers.auth_value_prefix IS '供应商默认认证值前缀，如 "Bearer "；最多 64 个字符且不含 CR/LF，默认 "Bearer "，可为空';
COMMENT ON COLUMN public.providers.extra_headers IS '供应商默认额外请求头数组，形如 [{"name":"anthropic-version","value":"2023-06-01"}]，最多 20 项，默认空数组';

COMMENT ON COLUMN public.channels.auth_type IS '渠道认证类型枚举：none 无认证、bearer Bearer 认证头、api_key_header API Key 头，默认 bearer；创建时从供应商模板复制为完整快照';
COMMENT ON COLUMN public.channels.auth_header_name IS '渠道认证请求头名称，如 Authorization 或 x-api-key；auth_type 为 bearer/api_key_header 时必填，默认 Authorization，可为空；后续独立维护，不随供应商变化';
COMMENT ON COLUMN public.channels.auth_value_prefix IS '渠道认证值前缀，如 "Bearer "；最多 64 个字符且不含 CR/LF，默认 "Bearer "，可为空';
COMMENT ON COLUMN public.channels.extra_headers IS '渠道额外请求头数组，形如 [{"name":"anthropic-version","value":"2023-06-01"}]，最多 20 项，默认空数组';
