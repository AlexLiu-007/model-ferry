-- 0050_tenant_rate_limits.sql
-- 租户级 RPM/TPM 限流配置：与 Key 级限额同时生效，租户级为聚合总闸。
-- 既有租户默认 NULL（不额外限制）；正整数为每分钟限额。

ALTER TABLE public.tenants
    ADD COLUMN rpm_limit bigint
        CONSTRAINT tenants_rpm_limit_positive CHECK (rpm_limit IS NULL OR rpm_limit > 0),
    ADD COLUMN tpm_limit bigint
        CONSTRAINT tenants_tpm_limit_positive CHECK (tpm_limit IS NULL OR tpm_limit > 0);

COMMENT ON COLUMN public.tenants.rpm_limit IS '租户级每分钟请求数（RPM）限额；NULL 表示租户层不额外限制；所有 Key 聚合计数';
COMMENT ON COLUMN public.tenants.tpm_limit IS '租户级每分钟 Token 数（TPM）限额；NULL 表示租户层不额外限制；所有 Key 聚合计数';
