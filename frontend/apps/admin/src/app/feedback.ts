import type { ReactNode } from 'react';
import { ApiError } from '@model-ferry/shared-http';

export interface ErrorNotifier {
  error: (config: { message: ReactNode; description?: ReactNode }) => unknown;
}

export const showApiError = (
  notifier: ErrorNotifier,
  error: unknown,
  fallback: string
): void => {
  const message =
    error instanceof Error && error.message ? error.message : fallback;
  let description: string | undefined;
  if (error instanceof ApiError) {
    description = `错误码：${error.code}${
      error.requestId ? ` · 请求 ID：${error.requestId}` : ''
    }`;
  }
  notifier.error({ message, description });
};
