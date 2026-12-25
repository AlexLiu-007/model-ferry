DELETE FROM public.email_verification_codes;

ALTER TABLE public.email_verification_codes
    DROP COLUMN code_salt,
    DROP COLUMN code_hash,
    ADD COLUMN code text NOT NULL;

COMMENT ON TABLE public.email_verification_codes IS '邮箱验证码记录，用于门户租户注册与成员邀请注册的邮箱归属验证；验证码按调试需要明文保存';
COMMENT ON COLUMN public.email_verification_codes.code IS '验证码明文（6 位数字），用于开发调试时直接查看与一次性校验；不得写入日志、审计或接口响应（dev 调试响应 dev_code 除外）';
