-- 0048_tenant_discount_batch.sql
-- 租户折扣批次：一次创建（同租户/渠道/上游 Key/折扣/状态、同一事务时间）的多模型规则共享 batch_id，
-- 管理端列表按批次聚合展示与编辑；历史数据按创建时间与作用域回填分组。幂等可重复执行。

ALTER TABLE public.tenant_discounts
    ADD COLUMN IF NOT EXISTS batch_id uuid;

UPDATE public.tenant_discounts d
SET batch_id = grp.batch_id
FROM (
    SELECT
        tenant_id,
        channel_id,
        channel_key_id,
        discount_bp,
        status,
        created_at,
        md5(
            tenant_id::text || ':' ||
            COALESCE(channel_id::text, '') || ':' ||
            COALESCE(channel_key_id::text, '') || ':' ||
            discount_bp::text || ':' ||
            status || ':' ||
            created_at::text
        )::uuid AS batch_id
    FROM public.tenant_discounts
    GROUP BY tenant_id, channel_id, channel_key_id, discount_bp, status, created_at
) grp
WHERE d.batch_id IS NULL
  AND d.tenant_id = grp.tenant_id
  AND d.channel_id IS NOT DISTINCT FROM grp.channel_id
  AND d.channel_key_id IS NOT DISTINCT FROM grp.channel_key_id
  AND d.discount_bp = grp.discount_bp
  AND d.status = grp.status
  AND d.created_at = grp.created_at;

UPDATE public.tenant_discounts
SET batch_id = gen_random_uuid()
WHERE batch_id IS NULL;

ALTER TABLE public.tenant_discounts
    ALTER COLUMN batch_id SET DEFAULT gen_random_uuid();
ALTER TABLE public.tenant_discounts
    ALTER COLUMN batch_id SET NOT NULL;

CREATE INDEX IF NOT EXISTS tenant_discounts_batch_idx
    ON public.tenant_discounts (batch_id);

COMMENT ON COLUMN public.tenant_discounts.batch_id IS '租户折扣批次 ID：同一次创建（含多模型批量创建）的规则共享同一批次，管理端按批次聚合展示、编辑与删除';
