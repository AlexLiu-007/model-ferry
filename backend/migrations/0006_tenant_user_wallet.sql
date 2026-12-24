CREATE TABLE public.tenants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    contact_email text,
    contact_phone text,
    remark text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE public.users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    email text NOT NULL,
    display_name text NOT NULL,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX users_lower_email_key ON public.users (lower(email));
CREATE INDEX users_tenant_id_idx ON public.users (tenant_id);

CREATE TABLE public.wallets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL UNIQUE REFERENCES public.tenants(id),
    balance bigint NOT NULL DEFAULT 0,
    frozen bigint NOT NULL DEFAULT 0,
    currency text NOT NULL DEFAULT 'CNY',
    credit_limit bigint NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE public.quota_ledger (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    idempotency_key text NOT NULL UNIQUE,
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    wallet_id uuid NOT NULL REFERENCES public.wallets(id),
    user_id uuid REFERENCES public.users(id),
    kind text NOT NULL CHECK (kind IN ('reserve', 'commit', 'refund', 'topup', 'recharge_approve', 'recharge_reject', 'adjust')),
    amount bigint NOT NULL,
    balance_after bigint NOT NULL,
    ref_id text,
    operator_type text,
    operator_id text,
    note text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX quota_ledger_wallet_created_idx ON public.quota_ledger (wallet_id, created_at DESC);
CREATE INDEX quota_ledger_tenant_created_idx ON public.quota_ledger (tenant_id, created_at DESC);

COMMENT ON TABLE public.tenants IS '租户，计费与资源归属的主体，运营在管理后台维护';
COMMENT ON COLUMN public.tenants.id IS '租户唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.tenants.name IS '租户名称，展示与检索用，1~64 个字符';
COMMENT ON COLUMN public.tenants.slug IS '租户短标识，全局唯一，仅小写字母、数字与短横线，用于 URL 与资源命名';
COMMENT ON COLUMN public.tenants.status IS '租户状态，active 为启用、disabled 为停用，默认 active';
COMMENT ON COLUMN public.tenants.contact_email IS '租户联系邮箱，可为空';
COMMENT ON COLUMN public.tenants.contact_phone IS '租户联系电话，可为空';
COMMENT ON COLUMN public.tenants.remark IS '租户备注，默认空字符串';
COMMENT ON COLUMN public.tenants.created_at IS '租户创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.tenants.updated_at IS '租户最后更新时间（带时区），默认当前时间';

COMMENT ON TABLE public.users IS 'C 端租户用户，归属某个租户，与管理端管理员账号完全隔离；本表不保存密码或会话字段';
COMMENT ON COLUMN public.users.id IS '用户唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.users.tenant_id IS '用户所属租户，外键关联 tenants.id，创建后不可变更';
COMMENT ON COLUMN public.users.email IS '用户邮箱，原样保留输入大小写；唯一性比较不区分大小写';
COMMENT ON COLUMN public.users.display_name IS '用户展示名称，1~64 个字符';
COMMENT ON COLUMN public.users.status IS '用户状态，active 为启用、disabled 为停用，默认 active';
COMMENT ON COLUMN public.users.created_at IS '用户创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.users.updated_at IS '用户最后更新时间（带时区），默认当前时间';

COMMENT ON TABLE public.wallets IS '租户钱包，与租户一对一，金额为最小货币单位整数（分）；余额只能通过账本追加变动';
COMMENT ON COLUMN public.wallets.id IS '钱包唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.wallets.tenant_id IS '钱包所属租户，外键关联 tenants.id，一个租户只能有一个钱包';
COMMENT ON COLUMN public.wallets.balance IS '钱包可用余额，最小货币单位整数（分），默认 0；等于该钱包账本记录金额之和';
COMMENT ON COLUMN public.wallets.frozen IS '钱包冻结金额，最小货币单位整数（分），默认 0';
COMMENT ON COLUMN public.wallets.currency IS '钱包币种，默认 CNY；金额不做浮点存储与换算';
COMMENT ON COLUMN public.wallets.credit_limit IS '钱包信用额度，最小货币单位整数（分），默认 0';
COMMENT ON COLUMN public.wallets.version IS '钱包版本号，每次余额成功变动加一，用于乐观锁与并发校验，默认 0';
COMMENT ON COLUMN public.wallets.created_at IS '钱包创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.wallets.updated_at IS '钱包最后更新时间（带时区），默认当前时间';

COMMENT ON TABLE public.quota_ledger IS '额度账本，只追加不修改；钱包余额的唯一写入来源，按 idempotency_key 保证幂等';
COMMENT ON COLUMN public.quota_ledger.id IS '账本记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.quota_ledger.idempotency_key IS '幂等键，全局唯一；相同幂等键重放不会重复入账';
COMMENT ON COLUMN public.quota_ledger.tenant_id IS '账本记录所属租户，外键关联 tenants.id';
COMMENT ON COLUMN public.quota_ledger.wallet_id IS '账本记录所属钱包，外键关联 wallets.id';
COMMENT ON COLUMN public.quota_ledger.user_id IS '关联的租户用户，可为空，外键关联 users.id';
COMMENT ON COLUMN public.quota_ledger.kind IS '账本类型枚举：reserve、commit、refund、topup、recharge_approve、recharge_reject、adjust';
COMMENT ON COLUMN public.quota_ledger.amount IS '金额增量，最小货币单位整数（分），入账为正、扣减为负，不可为 0';
COMMENT ON COLUMN public.quota_ledger.balance_after IS '本次记账完成后的钱包余额，最小货币单位整数（分）';
COMMENT ON COLUMN public.quota_ledger.ref_id IS '关联业务单据标识，可为空';
COMMENT ON COLUMN public.quota_ledger.operator_type IS '操作者类型，可为空，如 admin、system';
COMMENT ON COLUMN public.quota_ledger.operator_id IS '操作者标识，可为空';
COMMENT ON COLUMN public.quota_ledger.note IS '账本备注，默认空字符串，不得写入敏感信息';
COMMENT ON COLUMN public.quota_ledger.created_at IS '账本记录创建时间（带时区），默认当前时间；记录只追加不修改';
