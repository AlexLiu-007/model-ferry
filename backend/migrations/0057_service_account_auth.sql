-- 0057_service_account_auth.sql
-- 渠道认证新增 service_account（Google Service Account 私钥自动签发 JWT 换取 OAuth2 access token），
-- 用于 Vertex AI / Google API 渠道；新增服务账号邮箱、token 端点与 scope 配置列。
-- 私钥本身仍保存在 channel_keys.secret_ciphertext（AES-256-GCM 加密），不落 auth_config。
-- 幂等：ADD COLUMN IF NOT EXISTS + DROP CONSTRAINT IF EXISTS + ADD CONSTRAINT；0001~0056 未改动。

ALTER TABLE public.channels
    ADD COLUMN IF NOT EXISTS service_account_email text,
    ADD COLUMN IF NOT EXISTS service_account_token_uri text,
    ADD COLUMN IF NOT EXISTS service_account_scope text;

ALTER TABLE public.channels
    DROP CONSTRAINT IF EXISTS channels_auth_type_check;
ALTER TABLE public.channels
    ADD CONSTRAINT channels_auth_type_check
        CHECK (auth_type IN ('none', 'bearer', 'api_key_header', 'service_account'));

COMMENT ON COLUMN public.channels.auth_type IS '渠道认证类型枚举：none 无认证、bearer Bearer 认证头、api_key_header API Key 头、service_account Google Service Account 私钥自动换取 OAuth2 token，默认 bearer';
COMMENT ON COLUMN public.channels.service_account_email IS 'Service Account 邮箱（client_email）；渠道密钥为 PEM 私钥时必填，为完整 Service Account JSON 时可留空并取 JSON 内 client_email';
COMMENT ON COLUMN public.channels.service_account_token_uri IS 'Service Account OAuth2 token 端点（可选，默认取密钥 JSON 的 token_uri 或 https://oauth2.googleapis.com/token）';
COMMENT ON COLUMN public.channels.service_account_scope IS 'Service Account OAuth2 scope（可选，默认 https://www.googleapis.com/auth/cloud-platform）';
