-- 密码生命周期：
-- 1. 管理员与租户账号密码默认 30 天后到期；
-- 2. 重置密码后标记 must_change，登录后需立即修改；
-- 3. 现有账号从本次迁移时间起获得 30 天有效期（避免上线即过期）。

ALTER TABLE public.admin_users
    ADD COLUMN password_changed_at timestamptz,
    ADD COLUMN password_expires_at timestamptz,
    ADD COLUMN password_must_change boolean NOT NULL DEFAULT false;

ALTER TABLE public.users
    ADD COLUMN password_changed_at timestamptz,
    ADD COLUMN password_expires_at timestamptz,
    ADD COLUMN password_must_change boolean NOT NULL DEFAULT false;

UPDATE public.admin_users
SET password_changed_at = now(),
    password_expires_at = now() + interval '30 days',
    password_must_change = false
WHERE password_hash IS NOT NULL;

UPDATE public.users
SET password_changed_at = now(),
    password_expires_at = now() + interval '30 days',
    password_must_change = false
WHERE password_hash IS NOT NULL;

COMMENT ON COLUMN public.admin_users.password_changed_at IS
    '最近一次设置/修改/重置密码的时间（带时区）；由密码生命周期触发器维护';
COMMENT ON COLUMN public.admin_users.password_expires_at IS
    '密码到期时间（带时区）；默认自最近一次设置/修改/重置密码起 30 天';
COMMENT ON COLUMN public.admin_users.password_must_change IS
    '是否必须在登录后修改密码；重置密码生成的临时密码为 true，修改密码后为 false';
COMMENT ON COLUMN public.users.password_changed_at IS
    '最近一次设置/修改/重置密码的时间（带时区）；由密码生命周期触发器维护';
COMMENT ON COLUMN public.users.password_expires_at IS
    '密码到期时间（带时区）；默认自最近一次设置/修改/重置密码起 30 天';
COMMENT ON COLUMN public.users.password_must_change IS
    '是否必须在登录后修改密码；重置密码生成的临时密码为 true，修改密码后为 false';

CREATE OR REPLACE FUNCTION public.set_password_lifecycle()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.password_hash IS NULL OR btrim(NEW.password_hash) = '' THEN
        NEW.password_changed_at := NULL;
        NEW.password_expires_at := NULL;
        NEW.password_must_change := false;
    ELSE
        NEW.password_changed_at := now();
        NEW.password_expires_at := now() + interval '30 days';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER admin_users_password_lifecycle
    BEFORE INSERT OR UPDATE OF password_hash ON public.admin_users
    FOR EACH ROW
    EXECUTE FUNCTION public.set_password_lifecycle();

CREATE TRIGGER users_password_lifecycle
    BEFORE INSERT OR UPDATE OF password_hash ON public.users
    FOR EACH ROW
    EXECUTE FUNCTION public.set_password_lifecycle();
