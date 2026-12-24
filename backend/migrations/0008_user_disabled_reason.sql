ALTER TABLE public.users ADD COLUMN disabled_reason text
  CHECK (disabled_reason IN ('manual', 'tenant_disabled'));

COMMENT ON COLUMN public.users.disabled_reason IS '禁用原因：manual=管理员手动禁用；tenant_disabled=租户禁用连带（可批量恢复）';
