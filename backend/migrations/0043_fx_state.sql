-- 0043_fx_state.sql
-- REQ-038：新增汇率状态单行表 fx_state，作为 fx_revision 的权威来源；
-- 网关快照 fx_revision 与 worker 写入汇率/设置重算后的 revision 均以此表为准。
-- 迁移可重复执行（幂等）：CREATE TABLE IF NOT EXISTS + INSERT ... ON CONFLICT DO NOTHING；
-- 0001~0042 未改动。

CREATE TABLE IF NOT EXISTS public.fx_state (
    id integer PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    revision bigint NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO public.fx_state (id, revision) VALUES (1, 0) ON CONFLICT (id) DO NOTHING;

COMMENT ON TABLE public.fx_state IS '汇率状态表（单行）：记录汇率修订号 fx_state.revision 与最近更新时间；每次抓取汇率或设置重算后 revision 单调递增';
COMMENT ON COLUMN public.fx_state.id IS '固定主键，恒为 1（CHECK 约束保证单行），默认 1';
COMMENT ON COLUMN public.fx_state.revision IS '汇率修订号，单调递增，初始 0；网关快照 fx_revision 与计费事件 fx_revision 以此为准';
COMMENT ON COLUMN public.fx_state.updated_at IS '最近一次汇率修订更新时间（带时区），默认当前时间';
