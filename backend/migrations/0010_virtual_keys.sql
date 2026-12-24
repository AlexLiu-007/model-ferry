CREATE TABLE public.virtual_keys (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    created_by uuid NOT NULL REFERENCES public.users(id),
    assigned_user_id uuid REFERENCES public.users(id),
    name text NOT NULL,
    key_hash bytea NOT NULL UNIQUE,
    key_prefix text NOT NULL,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    last_used_at timestamptz,
    disabled_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX virtual_keys_tenant_idx ON public.virtual_keys (tenant_id, created_at DESC);
CREATE INDEX virtual_keys_creator_idx ON public.virtual_keys (created_by);
CREATE INDEX virtual_keys_assigned_idx ON public.virtual_keys (assigned_user_id);

COMMENT ON TABLE public.virtual_keys IS '租户 API Key（虚拟密钥），归属租户；库中只存 SHA-256 哈希与展示前缀，明文仅创建时返回一次';
COMMENT ON COLUMN public.virtual_keys.id IS '虚拟密钥唯一标识，UUID 主键，默认由 gen_random_uuid() 生成；供未来 usage 记录以 key_id 引用';
COMMENT ON COLUMN public.virtual_keys.tenant_id IS '所属租户，外键关联 tenants.id；虚拟密钥归属租户而非个人';
COMMENT ON COLUMN public.virtual_keys.created_by IS '创建者，外键关联 users.id；owner 或 member 均可创建';
COMMENT ON COLUMN public.virtual_keys.assigned_user_id IS '分配目标用户，外键关联 users.id，可空；为空表示未分配，仅 owner 可设置或取消';
COMMENT ON COLUMN public.virtual_keys.name IS '密钥名称，1~64 个字符，去除首尾空白后非空且不含控制字符';
COMMENT ON COLUMN public.virtual_keys.key_hash IS '完整密钥的 SHA-256 哈希（32 字节），唯一约束；不存明文，列表/详情/审计均不返回';
COMMENT ON COLUMN public.virtual_keys.key_prefix IS '完整密钥前 12 个字符（sk-mf- 前缀加 6 位随机串），仅用于展示与识别';
COMMENT ON COLUMN public.virtual_keys.status IS '密钥状态枚举：active 启用、disabled 停用';
COMMENT ON COLUMN public.virtual_keys.last_used_at IS '最近使用时间（带时区），预留给网关数据面接入后更新，本阶段不写入';
COMMENT ON COLUMN public.virtual_keys.disabled_at IS '停用时间（带时区）；状态为 disabled 且原为 active 时写入，恢复 active 时清空';
COMMENT ON COLUMN public.virtual_keys.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.virtual_keys.updated_at IS '最后更新时间（带时区），默认当前时间；更新密钥时显式刷新';
