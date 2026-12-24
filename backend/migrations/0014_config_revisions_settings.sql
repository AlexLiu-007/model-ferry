CREATE TABLE public.config_revisions (
    id bigserial PRIMARY KEY,
    table_name text NOT NULL,
    op text NOT NULL,
    row_id text,
    summary text NOT NULL,
    author_type text NOT NULL DEFAULT 'system',
    actor_id uuid,
    detail jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT chk_config_revisions_table CHECK (table_name IN (
        'providers', 'channels', 'channel_keys', 'model_aliases',
        'route_targets', 'model_prices', 'groups')),
    CONSTRAINT chk_config_revisions_op CHECK (op IN ('insert', 'update', 'delete'))
);

CREATE INDEX idx_config_revisions_created ON public.config_revisions (created_at DESC, id DESC);
CREATE INDEX idx_config_revisions_table_created ON public.config_revisions (table_name, created_at DESC);

CREATE TABLE public.system_settings (
    key text PRIMARY KEY,
    value jsonb NOT NULL,
    updated_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION public.mf_bump_config_revision() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    v_row_id text;
    v_summary text;
    v_detail jsonb;
BEGIN
    IF TG_OP = 'DELETE' THEN
        v_row_id := OLD.id::text;
        v_summary := format('%s deleted %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('old_id', OLD.id);
    ELSIF TG_OP = 'UPDATE' THEN
        v_row_id := NEW.id::text;
        v_summary := format('%s updated %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('new_id', NEW.id);
    ELSE
        v_row_id := NEW.id::text;
        v_summary := format('%s created %s', TG_TABLE_NAME, v_row_id);
        v_detail := jsonb_build_object('new_id', NEW.id);
    END IF;
    INSERT INTO public.config_revisions (table_name, op, row_id, summary, detail)
    VALUES (TG_TABLE_NAME, lower(TG_OP), v_row_id, v_summary, v_detail);
    RETURN NULL;
END;
$$;

CREATE TRIGGER trg_providers_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.providers
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_channels_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.channels
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_channel_keys_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.channel_keys
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_model_aliases_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.model_aliases
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_route_targets_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.route_targets
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_model_prices_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.model_prices
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE TRIGGER trg_groups_config_revision
    AFTER INSERT OR UPDATE OR DELETE ON public.groups
    FOR EACH ROW EXECUTE FUNCTION public.mf_bump_config_revision();

CREATE INDEX IF NOT EXISTS idx_audit_logs_created ON public.audit_logs (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_logs_action_created ON public.audit_logs (action, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_logs_target ON public.audit_logs (target_type, target_id);

COMMENT ON TABLE public.config_revisions IS '配置变更版本流水，由 7 张配置表上的 AFTER 触发器自动写入；id 即单调递增的 revision';
COMMENT ON COLUMN public.config_revisions.id IS '版本号（bigserial 主键），单调递增，不回退；同一事务内的配置写入与版本行一起提交或回滚';
COMMENT ON COLUMN public.config_revisions.table_name IS '发生变更的配置表名，白名单：providers/channels/channel_keys/model_aliases/route_targets/model_prices/groups';
COMMENT ON COLUMN public.config_revisions.op IS '变更操作枚举：insert 新建、update 更新、delete 删除，由触发器 lower(TG_OP) 生成';
COMMENT ON COLUMN public.config_revisions.row_id IS '变更行的 id 文本快照（触发器取 NEW.id/OLD.id），便于按行追溯；不复制任何敏感列';
COMMENT ON COLUMN public.config_revisions.summary IS '人类可读的变更摘要，形如 "<表名> created|updated|deleted <row_id>"';
COMMENT ON COLUMN public.config_revisions.author_type IS '变更来源类型，默认 system（数据库触发器写入）；未来可按会话变量增强为 admin/portal_user';
COMMENT ON COLUMN public.config_revisions.actor_id IS '变更操作者 ID（当前触发器不设置，可空）；不建外键以免跨主体类型冲突';
COMMENT ON COLUMN public.config_revisions.detail IS '变更详情 JSON，仅含 new_id/old_id 等非敏感摘要；channel_keys 不复制 secret/ciphertext/hash';
COMMENT ON COLUMN public.config_revisions.created_at IS '版本行创建时间（带时区），默认当前时间；列表按此时刻与 id 倒序';

COMMENT ON TABLE public.system_settings IS '系统级设置键值表，键为白名单常量，值为 JSON；管理端 GET/PATCH，portal 行为开关按 primary 读取';
COMMENT ON COLUMN public.system_settings.key IS '设置键，主键；当前白名单：platform_name/portal_registration_enabled/portal_invite_enabled';
COMMENT ON COLUMN public.system_settings.value IS '设置值 JSON：platform_name 为 1~64 字符字符串，两个开关为 JSON bool';
COMMENT ON COLUMN public.system_settings.updated_by IS '最近一次更新该设置的管理员 ID（可空），不建外键以保留历史';
COMMENT ON COLUMN public.system_settings.created_at IS '设置行首次写入时间（带时区），默认当前时间';
COMMENT ON COLUMN public.system_settings.updated_at IS '设置行最后更新时间（带时区），默认当前时间；upsert 时刷新';

COMMENT ON FUNCTION public.mf_bump_config_revision() IS '配置表变更触发器函数：在 AFTER INSERT/UPDATE/DELETE 时为 7 张配置表各写一行 config_revisions，仅保存 id 摘要';
