ALTER TABLE public.virtual_keys
    ADD COLUMN approval_status text NOT NULL DEFAULT 'approved'
        CONSTRAINT virtual_keys_approval_status_check CHECK (approval_status IN ('pending', 'approved', 'rejected')),
    ADD COLUMN reviewed_by uuid REFERENCES public.users(id),
    ADD COLUMN reviewed_at timestamptz;

COMMENT ON COLUMN public.virtual_keys.approval_status IS '密钥审批状态枚举：pending 待审批、approved 已通过、rejected 已拒绝；owner 创建与既有 Key 默认 approved，member 创建为 pending；与 status 启停状态正交';
COMMENT ON COLUMN public.virtual_keys.reviewed_by IS '审批人，外键关联 users.id，可空；tenant owner 通过或拒绝成员自建 Key 时写入';
COMMENT ON COLUMN public.virtual_keys.reviewed_at IS '审批时间（带时区），可空；与 reviewed_by 同时写入';
