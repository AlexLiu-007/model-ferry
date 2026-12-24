CREATE TABLE public.usage_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    request_id text NOT NULL UNIQUE,
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    key_id uuid,
    key_prefix text NOT NULL DEFAULT '',
    key_name text NOT NULL DEFAULT '',
    user_id uuid,
    model text NOT NULL DEFAULT '',
    channel_id uuid,
    channel_name text NOT NULL DEFAULT '',
    status text NOT NULL CHECK (status IN ('success', 'error', 'canceled')),
    error_class text CHECK (error_class IS NULL OR error_class IN (
        'auth', 'permission', 'rate_limited', 'quota_exhausted', 'invalid_request',
        'context_length', 'content_filtered', 'overloaded', 'upstream_unavailable',
        'timeout_phase', 'stream_broken', 'client_canceled', 'internal')),
    http_status integer,
    prompt_tokens bigint NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens bigint NOT NULL DEFAULT 0 CHECK (completion_tokens >= 0),
    cached_input_tokens bigint NOT NULL DEFAULT 0 CHECK (cached_input_tokens >= 0),
    cache_write_tokens bigint NOT NULL DEFAULT 0 CHECK (cache_write_tokens >= 0),
    reasoning_tokens bigint NOT NULL DEFAULT 0 CHECK (reasoning_tokens >= 0),
    total_tokens bigint NOT NULL DEFAULT 0 CHECK (total_tokens >= 0),
    cost_micro bigint NOT NULL DEFAULT 0 CHECK (cost_micro >= 0),
    upstream_cost_micro bigint NOT NULL DEFAULT 0 CHECK (upstream_cost_micro >= 0),
    currency text NOT NULL DEFAULT 'USD' CHECK (char_length(currency) = 3),
    price_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb,
    raw_usage jsonb NOT NULL DEFAULT '{}'::jsonb,
    estimated boolean NOT NULL DEFAULT false,
    ttft_ms integer CHECK (ttft_ms IS NULL OR ttft_ms >= 0),
    duration_ms integer NOT NULL DEFAULT 0 CHECK (duration_ms >= 0),
    attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    error_message text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX usage_requests_created_idx ON public.usage_requests (created_at DESC);
CREATE INDEX usage_requests_tenant_created_idx ON public.usage_requests (tenant_id, created_at DESC);
CREATE INDEX usage_requests_tenant_key_created_idx ON public.usage_requests (tenant_id, key_id, created_at DESC);
CREATE INDEX usage_requests_model_created_idx ON public.usage_requests (model, created_at DESC);
CREATE INDEX usage_requests_channel_created_idx ON public.usage_requests (channel_id, created_at DESC);
CREATE INDEX usage_requests_status_created_idx ON public.usage_requests (status, created_at DESC);

CREATE TABLE public.usage_attempts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    request_id text NOT NULL,
    attempt_index integer NOT NULL CHECK (attempt_index >= 1),
    tenant_id uuid NOT NULL REFERENCES public.tenants(id),
    key_id uuid,
    key_prefix text NOT NULL DEFAULT '',
    channel_id uuid,
    channel_name text NOT NULL DEFAULT '',
    upstream_model text NOT NULL DEFAULT '',
    status text NOT NULL CHECK (status IN ('success', 'error')),
    error_class text CHECK (error_class IS NULL OR error_class IN (
        'auth', 'permission', 'rate_limited', 'quota_exhausted', 'invalid_request',
        'context_length', 'content_filtered', 'overloaded', 'upstream_unavailable',
        'timeout_phase', 'stream_broken', 'client_canceled', 'internal')),
    http_status integer,
    prompt_tokens bigint NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens bigint NOT NULL DEFAULT 0 CHECK (completion_tokens >= 0),
    cached_input_tokens bigint NOT NULL DEFAULT 0 CHECK (cached_input_tokens >= 0),
    cache_write_tokens bigint NOT NULL DEFAULT 0 CHECK (cache_write_tokens >= 0),
    reasoning_tokens bigint NOT NULL DEFAULT 0 CHECK (reasoning_tokens >= 0),
    total_tokens bigint NOT NULL DEFAULT 0 CHECK (total_tokens >= 0),
    cost_micro bigint NOT NULL DEFAULT 0 CHECK (cost_micro >= 0),
    upstream_cost_micro bigint NOT NULL DEFAULT 0 CHECK (upstream_cost_micro >= 0),
    ttft_ms integer CHECK (ttft_ms IS NULL OR ttft_ms >= 0),
    duration_ms integer NOT NULL DEFAULT 0 CHECK (duration_ms >= 0),
    error_message text NOT NULL DEFAULT '',
    raw_usage jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX usage_attempts_request_attempt_key ON public.usage_attempts (request_id, attempt_index);
CREATE INDEX usage_attempts_tenant_created_idx ON public.usage_attempts (tenant_id, created_at DESC);
CREATE INDEX usage_attempts_channel_created_idx ON public.usage_attempts (channel_id, created_at DESC);

COMMENT ON TABLE public.usage_requests IS '用量请求日志，一次网关请求一行；只读查询面（仪表盘/报表/日志），key/channel/user 为快照字段不建外键';
COMMENT ON COLUMN public.usage_requests.id IS '用量请求记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.usage_requests.request_id IS '网关请求唯一标识（全局唯一），对外详情与尝试关联均以此为键';
COMMENT ON COLUMN public.usage_requests.tenant_id IS '所属租户，外键关联 tenants.id；租户删除受外键约束';
COMMENT ON COLUMN public.usage_requests.key_id IS '调用使用的虚拟密钥 ID（快照引用，可空，不对 virtual_keys 建外键，密钥硬删后历史仍保留）';
COMMENT ON COLUMN public.usage_requests.key_prefix IS '虚拟密钥前缀快照（创建时展示用 12 字符），默认空字符串';
COMMENT ON COLUMN public.usage_requests.key_name IS '虚拟密钥名称快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.user_id IS '调用归属用户 ID（快照引用，可空，不建外键）';
COMMENT ON COLUMN public.usage_requests.model IS '对外请求的模型名快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.channel_id IS '命中的上游渠道 ID（快照引用，可空，不建外键）';
COMMENT ON COLUMN public.usage_requests.channel_name IS '命中的上游渠道名称快照，默认空字符串';
COMMENT ON COLUMN public.usage_requests.status IS '请求最终状态枚举：success 成功、error 失败、canceled 客户端取消';
COMMENT ON COLUMN public.usage_requests.error_class IS '错误分类枚举（13 类：auth/permission/rate_limited/quota_exhausted/invalid_request/context_length/content_filtered/overloaded/upstream_unavailable/timeout_phase/stream_broken/client_canceled/internal），成功或未分类为空';
COMMENT ON COLUMN public.usage_requests.http_status IS '返回给客户端的 HTTP 状态码，可空';
COMMENT ON COLUMN public.usage_requests.prompt_tokens IS '输入 prompt token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.completion_tokens IS '输出 completion token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.cached_input_tokens IS '命中缓存读取的输入 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.cache_write_tokens IS '写入缓存的输入 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.reasoning_tokens IS '推理思考 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.total_tokens IS '总 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.cost_micro IS '对租户计费的金额，整数微货币单位（1e-6），非负，默认 0';
COMMENT ON COLUMN public.usage_requests.upstream_cost_micro IS '上游成本金额，整数微货币单位（1e-6），非负，默认 0；cost_micro 减本列为毛利';
COMMENT ON COLUMN public.usage_requests.currency IS '币种代码，3 位大写字母，默认 USD';
COMMENT ON COLUMN public.usage_requests.price_snapshot IS '计价快照 JSON（价格版本/倍率等），默认空对象';
COMMENT ON COLUMN public.usage_requests.raw_usage IS '上游返回的原始用量 JSON，默认空对象';
COMMENT ON COLUMN public.usage_requests.estimated IS 'token 或成本是否为估算值，默认 false';
COMMENT ON COLUMN public.usage_requests.ttft_ms IS '首 token 延迟毫秒数（仅成功且有首包时记录），可空且非负';
COMMENT ON COLUMN public.usage_requests.duration_ms IS '请求总耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.attempt_count IS '上游尝试次数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_requests.error_message IS '错误摘要信息，默认空字符串（不含凭据）';
COMMENT ON COLUMN public.usage_requests.created_at IS '请求创建时间（带时区），默认当前时间；日志/聚合按此时刻倒序或 UTC 日界分组';

COMMENT ON TABLE public.usage_attempts IS '用量上游尝试明细，每次上游渠道尝试一行，用于请求详情下钻；request_id 不对 usage_requests 建外键';
COMMENT ON COLUMN public.usage_attempts.id IS '上游尝试记录唯一标识，UUID 主键，默认由 gen_random_uuid() 生成';
COMMENT ON COLUMN public.usage_attempts.request_id IS '所属网关请求标识（逻辑关联 usage_requests.request_id，不建外键）；与 attempt_index 联合唯一';
COMMENT ON COLUMN public.usage_attempts.attempt_index IS '同请求内的尝试序号，从 1 开始递增；与 request_id 联合唯一';
COMMENT ON COLUMN public.usage_attempts.tenant_id IS '所属租户，外键关联 tenants.id';
COMMENT ON COLUMN public.usage_attempts.key_id IS '调用使用的虚拟密钥 ID（快照引用，可空，不建外键）';
COMMENT ON COLUMN public.usage_attempts.key_prefix IS '虚拟密钥前缀快照，默认空字符串';
COMMENT ON COLUMN public.usage_attempts.channel_id IS '被尝试的上游渠道 ID（快照引用，可空，不建外键）';
COMMENT ON COLUMN public.usage_attempts.channel_name IS '被尝试的上游渠道名称快照，默认空字符串';
COMMENT ON COLUMN public.usage_attempts.upstream_model IS '发往上游的实际模型名快照，默认空字符串';
COMMENT ON COLUMN public.usage_attempts.status IS '本次尝试结果枚举：success 成功、error 失败';
COMMENT ON COLUMN public.usage_attempts.error_class IS '错误分类枚举（13 类，同 usage_requests.error_class），成功或未分类为空';
COMMENT ON COLUMN public.usage_attempts.http_status IS '上游返回的 HTTP 状态码，可空';
COMMENT ON COLUMN public.usage_attempts.prompt_tokens IS '本次尝试的输入 prompt token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.completion_tokens IS '本次尝试的输出 completion token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.cached_input_tokens IS '本次尝试命中缓存读取的输入 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.cache_write_tokens IS '本次尝试写入缓存的输入 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.reasoning_tokens IS '本次尝试的推理思考 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.total_tokens IS '本次尝试的总 token 数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.cost_micro IS '本次尝试对应成本金额，整数微货币单位（1e-6），非负，默认 0';
COMMENT ON COLUMN public.usage_attempts.upstream_cost_micro IS '本次尝试的上游成本金额，整数微货币单位（1e-6），非负，默认 0';
COMMENT ON COLUMN public.usage_attempts.ttft_ms IS '本次尝试的首 token 延迟毫秒数，可空且非负';
COMMENT ON COLUMN public.usage_attempts.duration_ms IS '本次尝试耗时毫秒数，非负整数，默认 0';
COMMENT ON COLUMN public.usage_attempts.error_message IS '本次尝试错误摘要信息，默认空字符串（不含凭据）';
COMMENT ON COLUMN public.usage_attempts.raw_usage IS '上游返回的原始用量 JSON，默认空对象';
COMMENT ON COLUMN public.usage_attempts.created_at IS '尝试记录创建时间（带时区），默认当前时间';
