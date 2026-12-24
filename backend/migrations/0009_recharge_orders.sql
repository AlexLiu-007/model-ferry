CREATE TABLE public.recharge_orders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    submitted_by uuid NOT NULL REFERENCES public.users(id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL DEFAULT 'CNY',
    transfer_ref text NOT NULL,
    remark text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    reviewed_by uuid REFERENCES public.admin_users(id),
    reviewed_at timestamptz,
    review_remark text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX recharge_orders_tenant_created_idx ON public.recharge_orders (tenant_id, created_at DESC);
CREATE INDEX recharge_orders_status_created_idx ON public.recharge_orders (status, created_at DESC);
CREATE INDEX recharge_orders_created_idx ON public.recharge_orders (created_at DESC);

CREATE TABLE public.recharge_attachments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id uuid NOT NULL REFERENCES public.recharge_orders(id) ON DELETE CASCADE,
    file_name text NOT NULL,
    content_type text NOT NULL,
    size_bytes bigint NOT NULL,
    content bytea NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX recharge_attachments_order_idx ON public.recharge_attachments (order_id);

COMMENT ON TABLE public.recharge_orders IS '充值申请单，租户 owner/member 在门户提交线下转账凭证，管理员在后台审核入账或驳回';
COMMENT ON COLUMN public.recharge_orders.id IS '充值申请单唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.recharge_orders.tenant_id IS '申请单所属租户，外键关联 tenants.id；审核通过后入账到该租户钱包';
COMMENT ON COLUMN public.recharge_orders.submitted_by IS '提交申请的租户用户，外键关联 users.id；owner 与 member 均可提交';
COMMENT ON COLUMN public.recharge_orders.amount IS '申请充值金额，最小货币单位整数（分），必须大于 0';
COMMENT ON COLUMN public.recharge_orders.currency IS '币种，默认 CNY；金额不做浮点存储与换算';
COMMENT ON COLUMN public.recharge_orders.transfer_ref IS '线下转账流水号，1~128 个字符，供管理员核对到账';
COMMENT ON COLUMN public.recharge_orders.remark IS '申请备注，默认空字符串，最多 500 个字符';
COMMENT ON COLUMN public.recharge_orders.status IS '申请单状态枚举：pending 待审核、approved 已通过、rejected 已驳回';
COMMENT ON COLUMN public.recharge_orders.reviewed_by IS '审核人，外键关联 admin_users.id；待审核时为空';
COMMENT ON COLUMN public.recharge_orders.reviewed_at IS '审核时间（带时区）；待审核时为空';
COMMENT ON COLUMN public.recharge_orders.review_remark IS '审核备注，通过时可为空，驳回时必填，最多 500 个字符';
COMMENT ON COLUMN public.recharge_orders.created_at IS '申请提交时间（带时区），默认当前时间';
COMMENT ON COLUMN public.recharge_orders.updated_at IS '最后更新时间（带时区），默认当前时间；审核时显式刷新';

COMMENT ON TABLE public.recharge_attachments IS '充值申请凭证附件，MVP 直接以 bytea 存储；列表与审计只暴露元数据，不记录附件内容';
COMMENT ON COLUMN public.recharge_attachments.id IS '附件唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.recharge_attachments.order_id IS '所属充值申请单，外键关联 recharge_orders.id，申请单删除时级联删除';
COMMENT ON COLUMN public.recharge_attachments.file_name IS '原始文件名，1~128 个字符，仅用于下载展示，不落磁盘';
COMMENT ON COLUMN public.recharge_attachments.content_type IS '附件 MIME 类型，仅允许 image/png、image/jpeg、image/webp、application/pdf';
COMMENT ON COLUMN public.recharge_attachments.size_bytes IS '附件解码后的字节数，单个附件不超过 2 MiB';
COMMENT ON COLUMN public.recharge_attachments.content IS '附件原始二进制内容（bytea），单张申请单最多 3 个附件';
COMMENT ON COLUMN public.recharge_attachments.created_at IS '附件创建时间（带时区），默认当前时间';
