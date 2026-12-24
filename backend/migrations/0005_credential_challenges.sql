CREATE TABLE public.credential_challenges (
    challenge_hash bytea PRIMARY KEY,
    purpose text NOT NULL CHECK (purpose IN ('login', 'change_password', 'admin_create', 'admin_reset')),
    key_id text NOT NULL,
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX credential_challenges_expires_at_idx ON public.credential_challenges (expires_at);

COMMENT ON TABLE public.credential_challenges IS '凭证加密的一次性挑战记录，仅保存挑战标识哈希用于跨副本防重放，不保存挑战原文、密文或私钥';
COMMENT ON COLUMN public.credential_challenges.challenge_hash IS '挑战标识原文的 SHA-256 哈希（bytea 主键），不保存挑战原文';
COMMENT ON COLUMN public.credential_challenges.purpose IS '挑战用途枚举：login、change_password、admin_create、admin_reset';
COMMENT ON COLUMN public.credential_challenges.key_id IS '签发挑战时使用的服务端密钥标识，消费时必须与当前密钥匹配';
COMMENT ON COLUMN public.credential_challenges.expires_at IS '挑战过期时间（带时区），过期后不可消费';
COMMENT ON COLUMN public.credential_challenges.used_at IS '挑战被原子消费的时间（带时区），为空表示尚未使用；非空后不可重放';
COMMENT ON COLUMN public.credential_challenges.created_at IS '挑战创建时间（带时区），默认当前时间';
