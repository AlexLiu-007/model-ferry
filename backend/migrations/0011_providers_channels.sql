CREATE TABLE public.providers (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    code text NOT NULL UNIQUE,
    name text NOT NULL,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    remark text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE public.channels (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_id uuid NOT NULL REFERENCES public.providers(id),
    name text NOT NULL,
    base_url text NOT NULL,
    weight integer NOT NULL DEFAULT 1 CHECK (weight >= 0 AND weight <= 1000),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    remark text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX channels_provider_name_key ON public.channels (provider_id, lower(name));
CREATE INDEX channels_provider_idx ON public.channels (provider_id);
CREATE INDEX channels_status_idx ON public.channels (status);

CREATE TABLE public.channel_keys (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    channel_id uuid NOT NULL REFERENCES public.channels(id),
    label text NOT NULL,
    secret_ciphertext text NOT NULL,
    secret_last4 text NOT NULL,
    priority_group text NOT NULL DEFAULT 'primary' CHECK (priority_group IN ('primary', 'fallback')),
    weight integer NOT NULL DEFAULT 1 CHECK (weight >= 0 AND weight <= 1000),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    expires_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX channel_keys_channel_label_key ON public.channel_keys (channel_id, lower(label));
CREATE INDEX channel_keys_channel_idx ON public.channel_keys (channel_id);
CREATE INDEX channel_keys_status_idx ON public.channel_keys (status);

COMMENT ON TABLE public.providers IS '上游模型供应商目录，管理端维护；被渠道引用时禁止删除';
COMMENT ON COLUMN public.providers.id IS '供应商唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.providers.code IS '供应商标识码，全局唯一，2~32 个字符，仅小写字母、数字与连字符，首字符为小写字母或数字；创建后不可修改';
COMMENT ON COLUMN public.providers.name IS '供应商显示名称，1~64 个字符';
COMMENT ON COLUMN public.providers.status IS '供应商状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.providers.remark IS '备注，最多 500 个字符，默认空字符串';
COMMENT ON COLUMN public.providers.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.providers.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.channels IS '供应商下的渠道，保存接入地址、权重与启停状态；有密钥时禁止删除';
COMMENT ON COLUMN public.channels.id IS '渠道唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.channels.provider_id IS '所属供应商，外键关联 providers.id；修改前需校验供应商存在';
COMMENT ON COLUMN public.channels.name IS '渠道名称，1~64 个字符；同一供应商下按小写形式唯一';
COMMENT ON COLUMN public.channels.base_url IS '渠道基础地址，必须以 http:// 或 https:// 开头，不含空白且不超过 255 个字符';
COMMENT ON COLUMN public.channels.weight IS '调度权重，整数 0~1000，默认 1';
COMMENT ON COLUMN public.channels.status IS '渠道状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.channels.remark IS '备注，最多 500 个字符，默认空字符串';
COMMENT ON COLUMN public.channels.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.channels.updated_at IS '最后更新时间（带时区），默认当前时间；更新时显式刷新';

COMMENT ON TABLE public.channel_keys IS '渠道密钥池，密钥仅以 AES-256-GCM 密文存储，列表与审计只暴露末 4 位';
COMMENT ON COLUMN public.channel_keys.id IS '渠道密钥唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.channel_keys.channel_id IS '所属渠道，外键关联 channels.id';
COMMENT ON COLUMN public.channel_keys.label IS '密钥标签，1~64 个字符；同一渠道下按小写形式唯一';
COMMENT ON COLUMN public.channel_keys.secret_ciphertext IS '密钥密文，格式 v1: + base64(nonce 12 字节 || ciphertext + tag)，不存明文，任何接口不返回';
COMMENT ON COLUMN public.channel_keys.secret_last4 IS '密钥明文末 4 个字符，仅用于展示识别；不返回完整密钥';
COMMENT ON COLUMN public.channel_keys.priority_group IS '优先级分组枚举：primary 主用、fallback 备用，默认 primary';
COMMENT ON COLUMN public.channel_keys.weight IS '调度权重，整数 0~1000，默认 1';
COMMENT ON COLUMN public.channel_keys.status IS '密钥状态枚举：active 启用、disabled 停用，默认 active';
COMMENT ON COLUMN public.channel_keys.expires_at IS '密钥过期时间（带时区），可为空；为空表示不过期';
COMMENT ON COLUMN public.channel_keys.created_at IS '创建时间（带时区），默认当前时间';
COMMENT ON COLUMN public.channel_keys.updated_at IS '最后更新时间（带时区），默认当前时间；轮换密钥时显式刷新';
