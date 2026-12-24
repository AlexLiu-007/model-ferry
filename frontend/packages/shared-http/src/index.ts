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
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  headers?: HeadersInit;
  signal?: AbortSignal;
}

export interface HttpClient {
  request<T>(path: string, options?: RequestOptions): Promise<T>;
}

interface ErrorBody {
  code?: string;
  message?: string;
  requestId?: string;
}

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

export const createHttpClient = (options: HttpClientOptions = {}): HttpClient => {
  const baseUrl = (options.baseUrl ?? '').replace(/\/+$/, '');

  return {
    async request<T>(path: string, requestOptions: RequestOptions = {}): Promise<T> {
      const token = options.getToken?.() ?? null;
      const headers = new Headers(requestOptions.headers);
      headers.set('Accept', 'application/json');
      if (requestOptions.body !== undefined && !headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
      }
      if (token && !headers.has('Authorization')) {
        headers.set('Authorization', `Bearer ${token}`);
      }

      const init: RequestInit = {
        method: requestOptions.method ?? 'GET',
        headers,
        signal: requestOptions.signal
      };
      if (requestOptions.body !== undefined) {
        init.body =
          typeof requestOptions.body === 'string'
            ? requestOptions.body
            : JSON.stringify(requestOptions.body);
      }

      let response: Response;
      try {
        response = await fetch(buildUrl(baseUrl, path), init);
      } catch (error) {
        if (error instanceof Error && error.name === 'AbortError') {
          throw error;
        }
        throw networkError();
      }

      let raw: string;
      try {
        raw = await response.text();
      } catch (error) {
        if (error instanceof Error && error.name === 'AbortError') {
          throw error;
        }
        throw networkError();
      }

      const payload = parsePayload(raw);
      if (!response.ok) {
        const errorBody = readErrorBody(payload);
        const requestId =
          errorBody.requestId ?? response.headers.get('x-request-id') ?? undefined;
        if (response.status === 401 && token) {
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
      }

      if (response.status === 204 || payload === undefined) {
        return undefined as T;
      }
      return payload as T;
    }
  };
};
