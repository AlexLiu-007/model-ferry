ALTER TABLE public.users
    ADD COLUMN removed_at timestamptz,
    ADD COLUMN removed_by uuid REFERENCES public.users(id);

ALTER TABLE public.users DROP CONSTRAINT users_disabled_reason_check;
ALTER TABLE public.users ADD CONSTRAINT users_disabled_reason_check
    CHECK (disabled_reason IN ('manual', 'tenant_disabled', 'removed'));

CREATE INDEX users_tenant_active_idx ON public.users (tenant_id) WHERE removed_at IS NULL;

COMMENT ON COLUMN public.users.removed_at IS '软移除时间；NULL=未移除；非空时成员不再出现在门户成员列表且无法登录，历史用量/Key/充值记录保留';
COMMENT ON COLUMN public.users.removed_by IS '执行软移除的门户用户 ID（租户 owner）';
COMMENT ON COLUMN public.users.disabled_reason IS '禁用原因：manual=管理员手动禁用；tenant_disabled=租户禁用连带（可批量恢复）；removed=租户管理员软移除成员';
