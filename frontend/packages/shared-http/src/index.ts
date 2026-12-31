export * from './credential';

export interface ApiErrorOptions {
  status: number;
  code: string;
  message: string;
  requestId?: string;
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId?: string;

  constructor(options: ApiErrorOptions) {
    super(options.message);
    this.name = 'ApiError';
    this.status = options.status;
    this.code = options.code;
    this.requestId = options.requestId;
  }
}

export interface HttpClientOptions {
  baseUrl?: string;
  getToken?: () => string | null;
  onUnauthorized?: () => void;
  timeoutMs?: number;
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  headers?: HeadersInit;
  signal?: AbortSignal;
  timeoutMs?: number;
}

export interface DownloadResponse {
  blob: Blob;
  fileName?: string;
  contentType?: string;
}

export interface HttpClient {
  request<T>(path: string, options?: RequestOptions): Promise<T>;
  download(path: string, options?: RequestOptions): Promise<DownloadResponse>;
}

interface ErrorBody {
  code?: string;
  message?: string;
  requestId?: string;
}

const DEFAULT_TIMEOUT_MS = 30_000;

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null;

const parsePayload = (raw: string): unknown => {
  if (!raw) {
    return undefined;
  }
  try {
    return JSON.parse(raw) as unknown;
  } catch {
    return raw;
  }
};

const readErrorBody = (payload: unknown): ErrorBody => {
  if (!isRecord(payload) || !isRecord(payload.error)) {
    return {};
  }
  const error = payload.error;
  return {
    code: typeof error.code === 'string' ? error.code : undefined,
    message: typeof error.message === 'string' ? error.message : undefined,
    requestId: typeof error.request_id === 'string' ? error.request_id : undefined
  };
};

const buildUrl = (baseUrl: string, path: string): string => {
  if (!baseUrl) {
    return path;
  }
  return `${baseUrl}/${path.replace(/^\/+/, '')}`;
};

const networkError = (): ApiError =>
  new ApiError({
    status: 0,
    code: 'network_error',
    message: '网络连接失败，请检查网络或服务状态后重试'
  });

const timeoutError = (): ApiError =>
  new ApiError({
    status: 0,
    code: 'timeout_error',
    message: '请求超时，请稍后重试'
  });

const makeSignal = (
  outerSignal: AbortSignal | undefined,
  timeoutMs: number | undefined
): {
  signal: AbortSignal | undefined;
  cleanup: () => void;
  timedOut: () => boolean;
} => {
  const timeout = timeoutMs ?? DEFAULT_TIMEOUT_MS;
  if (!outerSignal && timeout <= 0) {
    return { signal: undefined, cleanup: () => undefined, timedOut: () => false };
  }
  const controller = new AbortController();
  let didTimeout = false;
  const onAbort = () => {
    controller.abort(outerSignal?.reason);
  };
  if (outerSignal) {
    if (outerSignal.aborted) {
      controller.abort(outerSignal.reason);
    } else {
      outerSignal.addEventListener('abort', onAbort, { once: true });
    }
  }
  const timer =
    timeout > 0
      ? window.setTimeout(() => {
          didTimeout = true;
          controller.abort();
        }, timeout)
      : undefined;
  return {
    signal: controller.signal,
    cleanup: () => {
      if (timer !== undefined) {
        window.clearTimeout(timer);
      }
      outerSignal?.removeEventListener('abort', onAbort);
    },
    timedOut: () => didTimeout
  };
};

const parseFileName = (header: string | null): string | undefined => {
  if (!header) {
    return undefined;
  }
  const utf8 = /filename\*=UTF-8''([^;]+)/i.exec(header);
  if (utf8?.[1]) {
    try {
      return decodeURIComponent(utf8[1].trim());
    } catch {
      return utf8[1].trim();
    }
  }
  const plain = /filename="?([^";]+)"?/i.exec(header);
  return plain?.[1]?.trim();
};

export const createHttpClient = (options: HttpClientOptions = {}): HttpClient => {
  const baseUrl = (options.baseUrl ?? '').replace(/\/+$/, '');

  const send = async (
    path: string,
    requestOptions: RequestOptions,
    accept: string
  ): Promise<{ response: Response; timeout: ReturnType<typeof makeSignal> }> => {
    const token = options.getToken?.() ?? null;
    const headers = new Headers(requestOptions.headers);
    headers.set('Accept', accept);
    if (requestOptions.body !== undefined && !headers.has('Content-Type')) {
      headers.set('Content-Type', 'application/json');
    }
    if (token && !headers.has('Authorization')) {
      headers.set('Authorization', `Bearer ${token}`);
    }
    const timeout = makeSignal(
      requestOptions.signal,
      requestOptions.timeoutMs ?? options.timeoutMs
    );
    const init: RequestInit = {
      method: requestOptions.method ?? 'GET',
      headers,
      signal: timeout.signal
    };
    if (requestOptions.body !== undefined) {
      init.body =
        typeof requestOptions.body === 'string'
          ? requestOptions.body
          : JSON.stringify(requestOptions.body);
    }
    try {
      const response = await fetch(buildUrl(baseUrl, path), init);
      return { response, timeout };
    } catch (error) {
      timeout.cleanup();
      if (error instanceof Error && error.name === 'AbortError') {
        throw timeout.timedOut() ? timeoutError() : error;
      }
      throw networkError();
    }
  };

  const fail = async (
    response: Response,
    hadToken: boolean
  ): Promise<never> => {
    let raw = '';
    try {
      raw = await response.text();
    } catch {
      raw = '';
    }
    const errorBody = readErrorBody(parsePayload(raw));
    const requestId =
      errorBody.requestId ?? response.headers.get('x-request-id') ?? undefined;
    if (response.status === 401 && hadToken) {
      options.onUnauthorized?.();
    }
    throw new ApiError({
      status: response.status,
      code: errorBody.code ?? `http_${response.status}`,
      message:
        errorBody.message ??
        (response.statusText || `请求失败（HTTP ${response.status}）`),
      requestId
    });
  };

  return {
    async request<T>(path: string, requestOptions: RequestOptions = {}): Promise<T> {
      const hadToken = Boolean(options.getToken?.());
      const { response, timeout } = await send(
        path,
        requestOptions,
        'application/json'
      );
      try {
        if (!response.ok) {
          await fail(response, hadToken);
        }
        let raw: string;
        try {
          raw = await response.text();
        } catch (error) {
          if (error instanceof Error && error.name === 'AbortError') {
            throw timeout.timedOut() ? timeoutError() : error;
          }
          throw networkError();
        }
        const payload = parsePayload(raw);
        if (response.status === 204 || payload === undefined) {
          return undefined as T;
        }
        return payload as T;
      } finally {
        timeout.cleanup();
      }
    },

    async download(
      path: string,
      requestOptions: RequestOptions = {}
    ): Promise<DownloadResponse> {
      const hadToken = Boolean(options.getToken?.());
      const { response, timeout } = await send(path, requestOptions, '*/*');
      try {
        if (!response.ok) {
          await fail(response, hadToken);
        }
        let blob: Blob;
        try {
          blob = await response.blob();
        } catch (error) {
          if (error instanceof Error && error.name === 'AbortError') {
            throw timeout.timedOut() ? timeoutError() : error;
          }
          throw networkError();
        }
        const fileName = parseFileName(
          response.headers.get('content-disposition')
        );
        return {
          blob,
          fileName,
          contentType: response.headers.get('content-type') ?? undefined
        };
      } finally {
        timeout.cleanup();
      }
    }
  };
};

export interface PageResult<T> {
  items: T[];
  total: number;
}

export interface FetchAllPagesOptions {
  pageSize?: number;
  maxItems?: number;
}

export interface FetchAllResult<T> {
  items: T[];
  total: number;
  truncated: boolean;
}

export const fetchAllPages = async <T>(
  loader: (page: number, pageSize: number) => Promise<PageResult<T>>,
  options: FetchAllPagesOptions = {}
): Promise<FetchAllResult<T>> => {
  const pageSize = Math.max(1, Math.trunc(options.pageSize ?? 100));
  const maxItems = Math.max(pageSize, Math.trunc(options.maxItems ?? 2000));
  const items: T[] = [];
  let total = 0;
  let page = 1;
  while (items.length < maxItems) {
    const result = await loader(page, pageSize);
    total = result.total;
    items.push(...result.items);
    if (result.items.length === 0 || items.length >= total) {
      break;
    }
    page += 1;
  }
  return {
    items: items.slice(0, maxItems),
    total,
    truncated: total > Math.min(items.length, maxItems)
  };
};
