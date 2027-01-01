-- 站内通知中心：管理员与门户用户的持久化通知、已读状态与去重键。
CREATE TABLE IF NOT EXISTS public.notifications (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    recipient_type text NOT NULL CHECK (recipient_type IN ('admin', 'portal')),
    recipient_id uuid NOT NULL,
    kind text NOT NULL,
    title text NOT NULL,
    body text NOT NULL DEFAULT '',
    action_url text,
    dedupe_key text NOT NULL,
    read_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (recipient_type, recipient_id, dedupe_key)
);

CREATE INDEX IF NOT EXISTS notifications_recipient_created_idx
    ON public.notifications (recipient_type, recipient_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS notifications_unread_idx
    ON public.notifications (recipient_type, recipient_id) WHERE read_at IS NULL;

COMMENT ON TABLE public.notifications IS '管理员/门户用户站内通知；dedupe_key 防止同类通知重复写入';
COMMENT ON COLUMN public.notifications.recipient_type IS '接收者类型：admin 管理端账号，portal 门户用户';
COMMENT ON COLUMN public.notifications.read_at IS '已读时间；为空表示未读';
COMMENT ON COLUMN public.notifications.dedupe_key IS '接收者维度去重键，例如 password_expiry:{时间} 或 low_balance:{日期}';
