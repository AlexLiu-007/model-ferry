import type { ReactNode } from 'react';
import { ApiError } from '@model-ferry/shared-http';

export interface ErrorNotifier {
  error: (config: { message: ReactNode; description?: ReactNode }) => unknown;
}

export interface ApiErrorDetails {
  message: string;
  description?: string;
}

export const describeApiError = (
  error: unknown,
  fallback: string
): ApiErrorDetails => {
  const message =
    error instanceof Error && error.message ? error.message : fallback;
  if (error instanceof ApiError) {
    return {
      message,
      description: `错误码：${error.code}${
        error.requestId ? ` · 请求 ID：${error.requestId}` : ''
      }`
    };
  }
  return { message };
};

export const showApiError = (
  notifier: ErrorNotifier,
  error: unknown,
  fallback: string
): void => {
  notifier.error(describeApiError(error, fallback));
};
