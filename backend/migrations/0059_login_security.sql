-- 登录安全与密码策略：
-- 1. 管理员/租户账号登录失败计数与锁定时间；
-- 2. 可配置密码策略（有效期、提醒天数、临时密码长度、失败锁定、历史密码数量）；
-- 3. 密码历史表与触发器，用于禁止复用最近密码；
-- 4. 密码有效期触发器改为读取 password_policy 配置。

ALTER TABLE public.admin_users
    ADD COLUMN IF NOT EXISTS failed_login_attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS locked_until timestamptz;

ALTER TABLE public.users
    ADD COLUMN IF NOT EXISTS failed_login_attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS locked_until timestamptz;

CREATE TABLE IF NOT EXISTS public.password_policy (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    password_validity_days integer NOT NULL DEFAULT 30 CHECK (password_validity_days BETWEEN 1 AND 365),
    password_reminder_days integer NOT NULL DEFAULT 5 CHECK (password_reminder_days BETWEEN 0 AND 365),
    temporary_password_length integer NOT NULL DEFAULT 16 CHECK (temporary_password_length BETWEEN 8 AND 64),
    max_failed_login_attempts integer NOT NULL DEFAULT 5 CHECK (max_failed_login_attempts BETWEEN 1 AND 100),
    lockout_seconds integer NOT NULL DEFAULT 900 CHECK (lockout_seconds BETWEEN 0 AND 86400),
    password_history_count integer NOT NULL DEFAULT 3 CHECK (password_history_count BETWEEN 0 AND 20),
    updated_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO public.password_policy (id)
VALUES (true)
ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.password_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_type text NOT NULL CHECK (user_type IN ('admin', 'portal')),
    user_id uuid NOT NULL,
    password_hash text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS password_history_user_created_idx
    ON public.password_history (user_type, user_id, created_at DESC);

INSERT INTO public.password_history (user_type, user_id, password_hash)
SELECT 'admin', id, password_hash
FROM public.admin_users
WHERE password_hash IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.password_history h
      WHERE h.user_type = 'admin' AND h.user_id = admin_users.id
  );

INSERT INTO public.password_history (user_type, user_id, password_hash)
SELECT 'portal', id, password_hash
FROM public.users
WHERE password_hash IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM public.password_history h
      WHERE h.user_type = 'portal' AND h.user_id = users.id
  );

CREATE OR REPLACE FUNCTION public.set_password_lifecycle()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    validity_days integer;
BEGIN
    IF NEW.password_hash IS NULL OR btrim(NEW.password_hash) = '' THEN
        NEW.password_changed_at := NULL;
        NEW.password_expires_at := NULL;
        NEW.password_must_change := false;
    ELSE
        SELECT password_validity_days INTO validity_days
        FROM public.password_policy WHERE id = true;
        IF validity_days IS NULL THEN
            validity_days := 30;
        END IF;
        NEW.password_changed_at := now();
        NEW.password_expires_at := now() + make_interval(days => validity_days);
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION public.record_password_history()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.password_hash IS NOT NULL AND btrim(NEW.password_hash) <> '' THEN
        INSERT INTO public.password_history (user_type, user_id, password_hash)
        VALUES (
            CASE WHEN TG_TABLE_NAME = 'admin_users' THEN 'admin' ELSE 'portal' END,
            NEW.id,
            NEW.password_hash
        );
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS admin_users_password_history ON public.admin_users;
CREATE TRIGGER admin_users_password_history
    AFTER INSERT OR UPDATE OF password_hash ON public.admin_users
    FOR EACH ROW
    EXECUTE FUNCTION public.record_password_history();

DROP TRIGGER IF EXISTS users_password_history ON public.users;
CREATE TRIGGER users_password_history
    AFTER INSERT OR UPDATE OF password_hash ON public.users
    FOR EACH ROW
    EXECUTE FUNCTION public.record_password_history();

COMMENT ON TABLE public.password_policy IS
    '密码与登录安全策略单行配置；密码有效期触发器读取 password_validity_days';
COMMENT ON TABLE public.password_history IS
    '管理员/租户用户历史密码哈希，用于禁止复用最近密码';
COMMENT ON COLUMN public.admin_users.failed_login_attempts IS '连续登录失败次数，登录成功后清零';
COMMENT ON COLUMN public.admin_users.locked_until IS '登录锁定截止时间，到期或登录成功后清零';
COMMENT ON COLUMN public.users.failed_login_attempts IS '连续登录失败次数，登录成功后清零';
COMMENT ON COLUMN public.users.locked_until IS '登录锁定截止时间，到期或登录成功后清零';
