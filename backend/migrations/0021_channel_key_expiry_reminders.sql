CREATE TABLE public.channel_key_expiry_reminders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key_id uuid NOT NULL REFERENCES public.channel_keys(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL,
    reminded_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX channel_key_expiry_reminders_key_expiry_key
    ON public.channel_key_expiry_reminders (key_id, expires_at);

COMMENT ON TABLE public.channel_key_expiry_reminders IS '渠道密钥过期提醒去重表：记录已发送提醒的密钥与到期时间，同一密钥同一到期时间只提醒一次';
COMMENT ON COLUMN public.channel_key_expiry_reminders.id IS '提醒记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.channel_key_expiry_reminders.key_id IS '被提醒的渠道密钥，外键关联 channel_keys.id；删除密钥时级联删除提醒记录';
COMMENT ON COLUMN public.channel_key_expiry_reminders.expires_at IS '发送提醒时密钥的过期时间（带时区），用于与密钥当前 expires_at 比对去重；修改到期时间后视为新周期可重新提醒';
COMMENT ON COLUMN public.channel_key_expiry_reminders.reminded_at IS '提醒邮件发送成功的时间（带时区），默认当前时间';
