-- 0027_billing_units_micro_cny.sql
-- 将钱包、账本、充值金额单位由「分」切换为 micro-CNY（1 元 = 1,000,000 micro），旧数据 ×10000；
-- quota_ledger 增加冻结增量/冻结后余额列，CHECK 放宽为 amount <> 0 OR frozen_delta <> 0。

UPDATE public.wallets
SET balance = balance * 10000,
    frozen = frozen * 10000,
    credit_limit = credit_limit * 10000;

UPDATE public.quota_ledger
SET amount = amount * 10000,
    balance_after = balance_after * 10000;

UPDATE public.recharge_orders
SET amount = amount * 10000;

ALTER TABLE public.quota_ledger
    ADD COLUMN frozen_delta bigint NOT NULL DEFAULT 0,
    ADD COLUMN frozen_after bigint NOT NULL DEFAULT 0;

DO $$
DECLARE
    v_constraint text;
BEGIN
    FOR v_constraint IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'public.quota_ledger'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) ILIKE '%amount%'
    LOOP
        EXECUTE format('ALTER TABLE public.quota_ledger DROP CONSTRAINT %I', v_constraint);
    END LOOP;
END
$$;

ALTER TABLE public.quota_ledger
    ADD CONSTRAINT quota_ledger_amount_or_frozen_check
        CHECK (amount <> 0 OR frozen_delta <> 0);

COMMENT ON TABLE public.wallets IS '租户钱包，与租户一对一，金额单位为 micro-CNY（1 元 = 1,000,000 micro）；余额只能通过账本追加变动';
COMMENT ON COLUMN public.wallets.balance IS '钱包可用余额，单位 micro-CNY（1e-6 元），默认 0；等于该钱包账本记录 amount 之和';
COMMENT ON COLUMN public.wallets.frozen IS '钱包冻结金额，单位 micro-CNY（1e-6 元），默认 0；等于该钱包账本记录 frozen_delta 之和';
COMMENT ON COLUMN public.wallets.currency IS '钱包币种，固定 CNY；金额为整数 micro-CNY，不做浮点存储与换算';
COMMENT ON COLUMN public.wallets.credit_limit IS '钱包信用额度，单位 micro-CNY（1e-6 元），默认 0；可用额 = balance + credit_limit - frozen';

COMMENT ON TABLE public.quota_ledger IS '额度账本，只追加不修改；钱包余额与冻结金额的唯一写入来源，按 idempotency_key 保证幂等';
COMMENT ON COLUMN public.quota_ledger.amount IS '余额增量，单位 micro-CNY（1e-6 元），入账为正、扣减为负；与 frozen_delta 至少一项非 0';
COMMENT ON COLUMN public.quota_ledger.balance_after IS '本次记账完成后的钱包余额，单位 micro-CNY（1e-6 元）';
COMMENT ON COLUMN public.quota_ledger.frozen_delta IS '冻结金额增量，单位 micro-CNY（1e-6 元），reserve 为正、commit/refund 为负，默认 0';
COMMENT ON COLUMN public.quota_ledger.frozen_after IS '本次记账完成后的钱包冻结金额，单位 micro-CNY（1e-6 元），默认 0';

COMMENT ON COLUMN public.recharge_orders.amount IS '申请充值金额，单位 micro-CNY（1e-6 元；1 元 = 1,000,000 micro），必须大于 0';
COMMENT ON COLUMN public.recharge_orders.currency IS '币种，固定 CNY；金额为整数 micro-CNY，不做浮点存储与换算';
