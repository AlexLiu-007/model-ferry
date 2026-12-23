COMMENT ON TABLE public.admin_users IS '平台管理员账号，保存管理后台登录账号及其角色与状态';
COMMENT ON COLUMN public.admin_users.id IS '管理员唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.admin_users.username IS '登录用户名，全局唯一';
COMMENT ON COLUMN public.admin_users.password_hash IS '登录密码的 Argon2 哈希值，不保存明文密码';
COMMENT ON COLUMN public.admin_users.display_name IS '管理后台展示名称';
COMMENT ON COLUMN public.admin_users.role IS '角色标识，决定管理员权限范围，默认 admin';
COMMENT ON COLUMN public.admin_users.status IS '账号状态，active 为启用、disabled 为禁用，默认 active';
COMMENT ON COLUMN public.admin_users.created_at IS '账号创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.admin_users.updated_at IS '账号最后更新时间（带时区），默认当前时间';

COMMENT ON TABLE public.admin_sessions IS '管理后台登录会话，用于令牌刷新、注销与登录审计';
COMMENT ON COLUMN public.admin_sessions.id IS '会话唯一标识，UUID 主键';
COMMENT ON COLUMN public.admin_sessions.admin_user_id IS '会话所属管理员，外键关联 admin_users.id';
COMMENT ON COLUMN public.admin_sessions.token_jti IS '访问令牌的唯一标识（JWT jti），用于定位与撤销令牌，可为空';
COMMENT ON COLUMN public.admin_sessions.expires_at IS '会话过期时间（带时区），为空表示未设置过期时间';
COMMENT ON COLUMN public.admin_sessions.revoked_at IS '会话撤销时间（带时区），为空表示尚未撤销；用于注销与审计';
COMMENT ON COLUMN public.admin_sessions.created_at IS '会话创建时间（带时区），默认当前时间';

COMMENT ON TABLE public.audit_logs IS '管理端操作审计日志，记录操作者、动作、对象与请求详情';
COMMENT ON COLUMN public.audit_logs.id IS '审计日志唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.audit_logs.actor_type IS '操作者类型，如 admin、system，可为空';
COMMENT ON COLUMN public.audit_logs.actor_id IS '操作者唯一标识（UUID），可为空；系统操作或未识别操作者时为空';
COMMENT ON COLUMN public.audit_logs.action IS '操作动作码，标识本次执行的操作类型';
COMMENT ON COLUMN public.audit_logs.target_type IS '操作对象类型，如 user、tenant，可为空';
COMMENT ON COLUMN public.audit_logs.target_id IS '操作对象标识，可为空';
COMMENT ON COLUMN public.audit_logs.detail IS '操作详情，JSONB 格式，默认为空对象 {}';
COMMENT ON COLUMN public.audit_logs.request_id IS '关联的请求 ID，用于串联请求日志与审计记录，可为空';
COMMENT ON COLUMN public.audit_logs.created_at IS '审计事件发生时间（带时区），默认当前时间';
