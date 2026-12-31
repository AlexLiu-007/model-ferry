-- 0056_gemini_usage_token_backfill.sql
-- 修复历史 Gemini generateContent 事件落库 token 为 0 的问题：按 raw_usage（usageMetadata）回填
-- usage_requests 与 usage_attempts 的 token 列（prompt=promptTokenCount，completion=candidatesTokenCount+thoughtsTokenCount，
-- cached_input=cachedContentTokenCount，reasoning=thoughtsTokenCount，total=totalTokenCount 或三项之和）。
-- 幂等：仅处理 token 全 0 且 raw_usage 含 promptTokenCount 的行，重复执行无变化；0001~0055 未改动。

UPDATE public.usage_requests
SET prompt_tokens = COALESCE((raw_usage->>'promptTokenCount')::bigint, 0),
    completion_tokens = COALESCE((raw_usage->>'candidatesTokenCount')::bigint, 0)
        + COALESCE((raw_usage->>'thoughtsTokenCount')::bigint, 0),
    cached_input_tokens = COALESCE((raw_usage->>'cachedContentTokenCount')::bigint, 0),
    reasoning_tokens = COALESCE((raw_usage->>'thoughtsTokenCount')::bigint, 0),
    total_tokens = COALESCE(
        (raw_usage->>'totalTokenCount')::bigint,
        COALESCE((raw_usage->>'promptTokenCount')::bigint, 0)
            + COALESCE((raw_usage->>'candidatesTokenCount')::bigint, 0)
            + COALESCE((raw_usage->>'thoughtsTokenCount')::bigint, 0)
    )
WHERE protocol = 'gemini_generate_content'
  AND prompt_tokens = 0
  AND completion_tokens = 0
  AND total_tokens = 0
  AND raw_usage ? 'promptTokenCount';

UPDATE public.usage_attempts AS a
SET prompt_tokens = COALESCE((a.raw_usage->>'promptTokenCount')::bigint, 0),
    completion_tokens = COALESCE((a.raw_usage->>'candidatesTokenCount')::bigint, 0)
        + COALESCE((a.raw_usage->>'thoughtsTokenCount')::bigint, 0),
    cached_input_tokens = COALESCE((a.raw_usage->>'cachedContentTokenCount')::bigint, 0),
    reasoning_tokens = COALESCE((a.raw_usage->>'thoughtsTokenCount')::bigint, 0),
    total_tokens = COALESCE(
        (a.raw_usage->>'totalTokenCount')::bigint,
        COALESCE((a.raw_usage->>'promptTokenCount')::bigint, 0)
            + COALESCE((a.raw_usage->>'candidatesTokenCount')::bigint, 0)
            + COALESCE((a.raw_usage->>'thoughtsTokenCount')::bigint, 0)
    )
WHERE a.prompt_tokens = 0
  AND a.completion_tokens = 0
  AND a.total_tokens = 0
  AND a.raw_usage ? 'promptTokenCount'
  AND EXISTS (
      SELECT 1 FROM public.usage_requests AS r
      WHERE r.request_id = a.request_id
        AND r.protocol = 'gemini_generate_content'
  );
