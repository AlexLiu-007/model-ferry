ALTER TABLE public.email_verification_codes
    DROP CONSTRAINT email_verification_codes_purpose_check;

ALTER TABLE public.email_verification_codes
    ADD CONSTRAINT email_verification_codes_purpose_check
    CHECK (purpose IN ('tenant_register', 'member_register', 'portal_login'));

COMMENT ON COLUMN public.email_verification_codes.purpose IS
    '验证码用途枚举：tenant_register 为租户开放注册、member_register 为成员邀请注册、portal_login 为门户验证码登录';
