export const AUTH_TOKEN_KEY = 'mf_portal_token';

export const getStoredToken = (): string | null =>
  window.localStorage.getItem(AUTH_TOKEN_KEY);

export const setStoredToken = (token: string): void => {
  window.localStorage.setItem(AUTH_TOKEN_KEY, token);
};

export const clearStoredToken = (): void => {
  window.localStorage.removeItem(AUTH_TOKEN_KEY);
};
