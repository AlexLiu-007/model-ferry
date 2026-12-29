interface JsonAttempt {
  parsed: boolean;
  value: unknown;
}

export interface ParsedUsageError {
  message: string;
  code: string;
  type: string;
  param: string;
  requestId: string;
  rawJson: string | null;
}

const asRecord = (value: unknown): Record<string, unknown> | null =>
  value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;

const pickString = (...values: unknown[]): string => {
  for (const value of values) {
    if (typeof value === 'string' && value.trim()) {
      return value.trim();
    }
    if (typeof value === 'number' && Number.isFinite(value)) {
      return String(value);
    }
  }
  return '';
};

const parseJsonObject = (text: string): JsonAttempt => {
  const trimmed = text.trim();
  if (!trimmed || (trimmed[0] !== '{' && trimmed[0] !== '[')) {
    return { parsed: false, value: undefined };
  }
  try {
    return { parsed: true, value: JSON.parse(trimmed) };
  } catch {
    return { parsed: false, value: undefined };
  }
};

const prettyJson = (value: unknown): string => {
  try {
    return JSON.stringify(value, null, 2) ?? '';
  } catch {
    return '';
  }
};

const rawJsonValue = (value: unknown): string => {
  if (value === null || value === undefined) {
    return '';
  }
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if (!trimmed) {
      return '';
    }
    const attempt = parseJsonObject(trimmed);
    return attempt.parsed ? prettyJson(attempt.value) : trimmed;
  }
  if (typeof value === 'object') {
    if (Array.isArray(value)) {
      return value.length > 0 ? prettyJson(value) : '';
    }
    const record = asRecord(value);
    return record && Object.keys(record).length > 0 ? prettyJson(value) : '';
  }
  return String(value);
};

const parseRecord = (value: unknown): Record<string, unknown> | null => {
  const record = asRecord(value);
  if (record) {
    return record;
  }
  if (Array.isArray(value)) {
    return { detail: value };
  }
  return null;
};

const formatDetailList = (detail: unknown[]): string =>
  detail
    .map((item) => {
      if (typeof item === 'string') {
        return item.trim();
      }
      if (typeof item === 'number' || typeof item === 'boolean') {
        return String(item);
      }
      const record = asRecord(item);
      if (!record) {
        return '';
      }
      const loc = Array.isArray(record.loc)
        ? record.loc.map((segment) => String(segment)).join('.')
        : pickString(record.loc, record.field, record.path);
      const message = pickString(
        record.msg,
        record.message,
        record.detail,
        record.description
      );
      if (loc && message) {
        return `${loc}: ${message}`;
      }
      return message || loc;
    })
    .filter((line) => line.length > 0)
    .join('\n');

export const parseUsageError = (
  message?: string | null,
  upstreamError?: unknown
): ParsedUsageError => {
  const text = (message ?? '').trim();
  let plainMessage = '';
  let rawJson: string | null = null;
  let record: Record<string, unknown> | null = null;

  if (text) {
    const attempt = parseJsonObject(text);
    if (attempt.parsed) {
      record = parseRecord(attempt.value);
      if (record) {
        rawJson = prettyJson(attempt.value) || null;
      } else {
        plainMessage =
          typeof attempt.value === 'string'
            ? attempt.value
            : String(attempt.value);
      }
    } else {
      plainMessage = text;
    }
  } else if (upstreamError !== undefined && upstreamError !== null) {
    let candidate: unknown = upstreamError;
    if (typeof upstreamError === 'string') {
      const attempt = parseJsonObject(upstreamError);
      candidate = attempt.parsed ? attempt.value : undefined;
      if (candidate === undefined && upstreamError.trim()) {
        plainMessage = upstreamError.trim();
      }
    }
    if (candidate !== undefined) {
      record = parseRecord(candidate);
      if (record) {
        rawJson = prettyJson(candidate) || null;
      }
    }
  }

  if (!record) {
    return {
      message: plainMessage,
      code: '',
      type: '',
      param: '',
      requestId: '',
      rawJson
    };
  }

  const nestedError = asRecord(record.error);
  const nestedDetail = asRecord(record.detail);
  const detailArray = Array.isArray(record.detail)
    ? record.detail
    : Array.isArray(nestedError?.detail)
      ? nestedError.detail
      : null;
  const candidates = [
    pickString(nestedError?.message),
    pickString(record.message),
    typeof record.detail === 'string' ? record.detail.trim() : '',
    pickString(nestedDetail?.message, nestedDetail?.detail, nestedDetail?.msg),
    pickString(nestedError?.detail),
    typeof record.error === 'string' ? record.error.trim() : '',
    pickString(record.msg, record.error_message, record.description)
  ];
  let resolvedMessage = candidates.find((candidate) => candidate.length > 0) ?? '';
  if (!resolvedMessage && detailArray) {
    resolvedMessage = formatDetailList(detailArray);
  }
  if (!resolvedMessage) {
    resolvedMessage = plainMessage;
  }

  return {
    message: resolvedMessage,
    code: pickString(
      record.code,
      nestedError?.code,
      nestedDetail?.code,
      record.error_code
    ),
    type: pickString(
      record.error_type,
      nestedError?.type,
      nestedDetail?.type,
      record.type === 'error' ? '' : record.type
    ),
    param: pickString(
      record.param,
      nestedError?.param,
      nestedDetail?.param,
      nestedError?.parameter
    ),
    requestId: pickString(
      record.request_id,
      nestedError?.request_id,
      nestedDetail?.request_id,
      record.requestId,
      nestedError?.requestId
    ),
    rawJson
  };
};

export interface UsageErrorPanelProps {
  errorClass?: string | null;
  httpStatus?: number | null;
  message?: string | null;
  upstreamError?: unknown;
  emptyMessage?: string;
}

export function UsageErrorPanel({
  errorClass,
  httpStatus,
  message,
  upstreamError,
  emptyMessage
}: UsageErrorPanelProps) {
  const parsed = parseUsageError(message, upstreamError);
  const upstreamRaw = rawJsonValue(upstreamError);
  const rawBlocks: Array<{ key: string; label: string; content: string }> = [];
  if (parsed.rawJson) {
    rawBlocks.push({
      key: 'error',
      label: '查看原始错误',
      content: parsed.rawJson
    });
  }
  if (upstreamRaw && upstreamRaw !== parsed.rawJson) {
    rawBlocks.push({
      key: 'upstream',
      label: '查看上游响应',
      content: upstreamRaw
    });
  }

  const badges: Array<{ text: string; tone: string }> = [];
  if (errorClass?.trim()) {
    badges.push({ text: errorClass.trim(), tone: 'code' });
  }
  if (httpStatus !== null && httpStatus !== undefined) {
    badges.push({ text: `HTTP ${httpStatus}`, tone: 'status' });
  }

  const facts: Array<{ label: string; value: string }> = [];
  if (parsed.code && parsed.code !== errorClass) {
    facts.push({ label: '错误码', value: parsed.code });
  }
  if (parsed.type && parsed.type !== errorClass) {
    facts.push({ label: '错误类型', value: parsed.type });
  }
  if (parsed.param) {
    facts.push({ label: '参数', value: parsed.param });
  }
  if (parsed.requestId) {
    facts.push({ label: '错误请求 ID', value: parsed.requestId });
  }

  return (
    <section
      className="usage-detail-error"
      role="alert"
      aria-label="错误信息"
    >
      <div className="usage-detail-error__head">
        <span className="usage-detail-error__title">
          <span className="usage-detail-error__icon" aria-hidden="true">
            !
          </span>
          <span>错误信息</span>
        </span>
        {badges.length > 0 ? (
          <span className="usage-detail-error__badges">
            {badges.map((badge) => (
              <span
                key={badge.text}
                className={`usage-detail-error__badge usage-detail-error__badge--${badge.tone}`}
              >
                {badge.text}
              </span>
            ))}
          </span>
        ) : null}
      </div>
      <p className="usage-detail-error__message">
        {parsed.message || emptyMessage || '请求失败，暂未返回错误信息。'}
      </p>
      {facts.length > 0 ? (
        <dl className="usage-detail-error__facts">
          {facts.map((fact) => (
            <div key={fact.label} className="usage-detail-error__fact">
              <dt>{fact.label}</dt>
              <dd>
                <code title={fact.value}>{fact.value}</code>
              </dd>
            </div>
          ))}
        </dl>
      ) : null}
      {rawBlocks.length > 0 ? (
        <div className="usage-detail-error__raws">
          {rawBlocks.map((block) => (
            <details key={block.key} className="usage-detail-error__raw">
              <summary>{block.label}</summary>
              <pre className="usage-detail-error__raw-json">
                {block.content}
              </pre>
            </details>
          ))}
        </div>
      ) : null}
    </section>
  );
}
