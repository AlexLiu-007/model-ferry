-- 0042_virtual_key_ciphertext.sql
-- REQ-057：虚拟 Key 完整明文加密存储列
-- 1. virtual_keys 新增可空 key_ciphertext text，保存新创建 Key 完整明文的 AES-256-GCM 密文；
--    仅 owner/创建者/被分配者可通过门户查看接口解密返回，列表/详情/日志/审计不落明文与密文；
-- 2. 迁移前既有 Key 该列为 NULL 且无法恢复，需重新创建 Key 才能回填；
-- 3. 迁移可重复执行（幂等）：ADD COLUMN IF NOT EXISTS + COMMENT ON COLUMN；
--    0001~0041 未改动。

ALTER TABLE public.virtual_keys
    ADD COLUMN IF NOT EXISTS key_ciphertext text;

COMMENT ON COLUMN public.virtual_keys.key_ciphertext IS '虚拟 Key 完整明文经 AES-256-GCM 加密后的密文（v1: 前缀），仅新创建的 Key 写入；仅 owner/创建者/被分配者可经门户查看接口解密返回；迁移前既有 Key 为空且不可恢复，需重新创建；不落日志/审计/列表';
