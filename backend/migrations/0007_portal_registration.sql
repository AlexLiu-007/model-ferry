ALTER TABLE public.users ADD COLUMN password_hash text;
ALTER TABLE public.users ADD COLUMN role text NOT NULL DEFAULT 'member'
    CHECK (role IN ('owner', 'member'));
ALTER TABLE public.users ADD COLUMN registered_via text NOT NULL DEFAULT 'admin_created'
    CHECK (registered_via IN ('admin_created', 'portal_signup', 'member_invite'));
ALTER TABLE public.users ADD COLUMN registered_at timestamptz NOT NULL DEFAULT now();
ALTER TABLE public.users ADD COLUMN last_login_at timestamptz;

CREATE UNIQUE INDEX users_tenant_owner_key ON public.users (tenant_id) WHERE role = 'owner';

CREATE TABLE public.tenant_member_invites (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    email text NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    invited_by uuid NOT NULL REFERENCES public.users(id),
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'accepted', 'revoked', 'expired')),
    expires_at timestamptz NOT NULL,
    accepted_by uuid REFERENCES public.users(id),
    accepted_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX tenant_member_invites_tenant_status_idx ON public.tenant_member_invites (tenant_id, status);
CREATE INDEX tenant_member_invites_email_status_idx ON public.tenant_member_invites (lower(email), status);
CREATE INDEX tenant_member_invites_expires_at_idx ON public.tenant_member_invites (expires_at);

CREATE TABLE public.portal_sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES public.users(id),
    token_jti text UNIQUE,
    expires_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX portal_sessions_user_id_idx ON public.portal_sessions (user_id);

ALTER TABLE public.credential_challenges DROP CONSTRAINT credential_challenges_purpose_check;
ALTER TABLE public.credential_challenges ADD CONSTRAINT credential_challenges_purpose_check
    CHECK (purpose IN ('login', 'change_password', 'admin_create', 'admin_reset',
                        'tenant_register', 'member_register', 'portal_login'));

COMMENT ON TABLE public.users IS 'C 端租户用户，归属某个租户，与管理端管理员账号完全隔离；保存门户登录密码哈希与注册来源，不保存会话令牌';
COMMENT ON COLUMN public.users.password_hash IS '门户登录密码的 Argon2id PHC 哈希；为空表示该用户不可通过门户登录，不保存明文密码';
COMMENT ON COLUMN public.users.role IS '租户内角色枚举：owner 为租户所有者（注册人），member 为普通成员；每租户至多一个 owner，由部分唯一索引 users_tenant_owner_key 保证';
COMMENT ON COLUMN public.users.registered_via IS '账号来源枚举：admin_created 为管理端历史创建、portal_signup 为门户开放注册租户、member_invite 为成员邀请注册';
COMMENT ON COLUMN public.users.registered_at IS '账号注册时间（带时区），默认当前时间';
COMMENT ON COLUMN public.users.last_login_at IS '最近一次门户登录成功时间（带时区），从未登录时为空';

COMMENT ON INDEX public.users_tenant_owner_key IS '每个租户至多一个 role=owner 用户的部分唯一索引';

COMMENT ON TABLE public.tenant_member_invites IS '租户成员邀请，仅租户 owner 可创建；令牌原文只在创建时返回一次，库中只保存 SHA-256 哈希';
COMMENT ON COLUMN public.tenant_member_invites.id IS '成员邀请唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.tenant_member_invites.tenant_id IS '邀请所属租户，外键关联 tenants.id';
COMMENT ON COLUMN public.tenant_member_invites.email IS '被邀请人邮箱（绑定注册邮箱，原样保留输入大小写；匹配不区分大小写）';
COMMENT ON COLUMN public.tenant_member_invites.token_hash IS '邀请令牌原文（32 字节 base64url）的 SHA-256 哈希（bytea），全局唯一；不保存令牌原文';
COMMENT ON COLUMN public.tenant_member_invites.invited_by IS '发出邀请的租户 owner 用户，外键关联 users.id';
COMMENT ON COLUMN public.tenant_member_invites.status IS '邀请状态枚举：pending 待接受、accepted 已接受、revoked 已撤销、expired 已过期';
COMMENT ON COLUMN public.tenant_member_invites.expires_at IS '邀请过期时间（带时区）；超过该时间后即使状态仍为 pending 也不可接受';
COMMENT ON COLUMN public.tenant_member_invites.accepted_by IS '接受邀请后创建的成员用户，外键关联 users.id；未接受时为空';
COMMENT ON COLUMN public.tenant_member_invites.accepted_at IS '邀请被接受的时间（带时区）；未接受时为空';
COMMENT ON COLUMN public.tenant_member_invites.created_at IS '邀请创建时间（带时区），默认当前时间';

COMMENT ON TABLE public.portal_sessions IS '门户登录会话，用于门户令牌校验、注销与登录审计；与 admin_sessions 相互隔离';
COMMENT ON COLUMN public.portal_sessions.id IS '门户会话唯一标识，UUID 主键';
COMMENT ON COLUMN public.portal_sessions.user_id IS '会话所属租户用户，外键关联 users.id';
COMMENT ON COLUMN public.portal_sessions.token_jti IS '门户访问令牌的唯一标识（JWT jti），全局唯一，用于定位与撤销令牌';
COMMENT ON COLUMN public.portal_sessions.expires_at IS '会话过期时间（带时区）；过期后令牌失效';
COMMENT ON COLUMN public.portal_sessions.revoked_at IS '会话撤销时间（带时区），为空表示尚未撤销；注销或强制下线时写入';
COMMENT ON COLUMN public.portal_sessions.created_at IS '会话创建时间（带时区），默认当前时间';

COMMENT ON COLUMN public.credential_challenges.purpose IS '挑战用途枚举：login、change_password、admin_create、admin_reset、tenant_register、member_register、portal_login';
