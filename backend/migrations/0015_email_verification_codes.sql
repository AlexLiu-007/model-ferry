CREATE TABLE public.email_verification_codes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    purpose text NOT NULL CHECK (purpose IN ('tenant_register', 'member_register')),
    email text NOT NULL,
    context_id uuid,
    code_salt bytea NOT NULL,
    code_hash bytea NOT NULL,
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    request_ip text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX email_verification_codes_email_purpose_created_idx
    ON public.email_verification_codes (lower(email), purpose, created_at DESC);
CREATE INDEX email_verification_codes_expires_at_idx
    ON public.email_verification_codes (expires_at);

COMMENT ON TABLE public.email_verification_codes IS '邮箱验证码记录，用于门户租户注册与成员邀请注册的邮箱归属验证；只保存验证码哈希，不保存明文';
COMMENT ON COLUMN public.email_verification_codes.id IS '验证码记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.email_verification_codes.purpose IS '验证码用途枚举：tenant_register 为租户开放注册、member_register 为成员邀请注册';
COMMENT ON COLUMN public.email_verification_codes.email IS '接收验证码的邮箱，原样保留输入大小写；匹配时不区分大小写';
COMMENT ON COLUMN public.email_verification_codes.context_id IS '成员邀请注册时绑定的 tenant_member_invites.id；租户开放注册为空';
COMMENT ON COLUMN public.email_verification_codes.code_salt IS '验证码哈希随机盐（16 字节），每条记录独立生成';
COMMENT ON COLUMN public.email_verification_codes.code_hash IS '验证码 SHA-256 哈希（32 字节），输入包含用途、邮箱、随机盐与验证码；不保存明文';
COMMENT ON COLUMN public.email_verification_codes.attempts IS '已尝试校验次数，达到上限后验证码失效，默认 0';
COMMENT ON COLUMN public.email_verification_codes.expires_at IS '验证码过期时间（带时区），过期后不可使用';
COMMENT ON COLUMN public.email_verification_codes.consumed_at IS '验证码被消费或作废的时间（带时区）；为空表示仍待校验';
COMMENT ON COLUMN public.email_verification_codes.request_ip IS '请求发送验证码的来源 IP 文本，可为空，仅用于排查';
COMMENT ON COLUMN public.email_verification_codes.created_at IS '验证码创建时间（带时区），默认当前时间；用于重发冷却与发送频率统计';
