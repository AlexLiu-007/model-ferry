ALTER TABLE public.admin_users ADD COLUMN email text NOT NULL;
ALTER TABLE public.admin_users ADD CONSTRAINT admin_users_email_shape_check CHECK (email ~ '^\S+@\S+$');
CREATE UNIQUE INDEX admin_users_email_lower_key ON public.admin_users (lower(email));
COMMENT ON COLUMN public.admin_users.email IS '管理员邮箱：原样保留输入的大小写；用于登录、通知与找回密码；唯一性比较不区分大小写';
