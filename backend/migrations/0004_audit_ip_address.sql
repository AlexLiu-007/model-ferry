ALTER TABLE public.audit_logs ADD COLUMN ip_address inet;
COMMENT ON COLUMN public.audit_logs.ip_address IS '触发该操作的客户端来源 IP（inet，支持 IPv4/IPv6）；由反向代理转发时仅信任可信代理提供的转发头；系统事件可为空';
