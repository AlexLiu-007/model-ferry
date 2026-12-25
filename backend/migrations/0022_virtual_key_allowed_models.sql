ALTER TABLE public.virtual_keys
    ADD COLUMN allowed_models text[] NOT NULL DEFAULT '{}'
    CONSTRAINT virtual_keys_allowed_models_no_empty CHECK (array_position(allowed_models, '') IS NULL);

COMMENT ON COLUMN public.virtual_keys.allowed_models IS '可访问模型别名规范名列表（model_aliases.name）；空数组表示不限制（可访问全部模型）；供 Phase 3 网关按 Key 校验访问范围';
