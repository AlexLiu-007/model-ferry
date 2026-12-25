ALTER TABLE public.virtual_keys
    ADD COLUMN rpm_limit integer
        CONSTRAINT virtual_keys_rpm_limit_positive CHECK (rpm_limit IS NULL OR rpm_limit > 0),
    ADD COLUMN tpm_limit bigint
        CONSTRAINT virtual_keys_tpm_limit_positive CHECK (tpm_limit IS NULL OR tpm_limit > 0);

COMMENT ON COLUMN public.virtual_keys.rpm_limit IS '每分钟请求数（RPM）限额；NULL 表示不限额；仅 owner 可设置；供 Phase 3 网关按 Key 限流';
COMMENT ON COLUMN public.virtual_keys.tpm_limit IS '每分钟 Token 数（TPM）限额；NULL 表示不限额；仅 owner 可设置；供 Phase 3 网关按 Key 限流';
