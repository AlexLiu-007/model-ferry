import { createHttpClient } from '@model-ferry/shared-http';
import { getStoredToken } from '../auth/auth-storage';

type UnauthorizedHandler = () => void;

let unauthorizedHandler: UnauthorizedHandler | null = null;

export const setUnauthorizedHandler = (
  handler: UnauthorizedHandler | null
): void => {
  unauthorizedHandler = handler;
};

export const httpClient = createHttpClient({
  baseUrl: import.meta.env.VITE_API_BASE_URL ?? '',
  getToken: getStoredToken,
  onUnauthorized: () => {
    unauthorizedHandler?.();
  }
});
