import { App } from 'antd';
import { useQueryClient } from '@tanstack/react-query';
import {
  createContext,
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode
} from 'react';
import {
  getCurrentUserRequest,
  loginRequest,
  logoutRequest,
  type AdminUser
} from '../api/auth';
import { setUnauthorizedHandler } from '../api/http';
import { showApiError } from '../app/feedback';
import {
  clearStoredToken,
  getStoredToken,
  setStoredToken
} from './auth-storage';

export interface AuthContextValue {
  user: AdminUser | null;
  initializing: boolean;
  login: (identifier: string, password: string) => Promise<void>;
  logout: () => Promise<void>;
  refreshUser?: () => Promise<void>;
}

export const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const { notification } = App.useApp();
  const [user, setUser] = useState<AdminUser | null>(null);
  const [initializing, setInitializing] = useState(() => getStoredToken() !== null);

  const resetSession = useCallback(() => {
    clearStoredToken();
    setUser(null);
    queryClient.clear();
  }, [queryClient]);

  useEffect(() => {
    let active = true;

    setUnauthorizedHandler(() => {
      if (active) {
        resetSession();
      }
    });

    if (!getStoredToken()) {
      setInitializing(false);
      return () => {
        active = false;
        setUnauthorizedHandler(null);
      };
    }

    setInitializing(true);
    void getCurrentUserRequest()
      .then((currentUser) => {
        if (active) {
          setUser(currentUser);
        }
      })
      .catch((error: unknown) => {
        if (!active) {
          return;
        }
        resetSession();
        showApiError(notification, error, '登录状态校验失败，请重新登录');
      })
      .finally(() => {
        if (active) {
          setInitializing(false);
        }
      });

    return () => {
      active = false;
      setUnauthorizedHandler(null);
    };
  }, [notification, resetSession]);

  const login = useCallback(
    async (identifier: string, password: string) => {
      const result = await loginRequest({ identifier, password });
      queryClient.clear();
      setStoredToken(result.access_token);
      setUser(result.user);
    },
    [queryClient]
  );

  const logout = useCallback(async () => {
    try {
      await logoutRequest();
    } catch (error) {
      resetSession();
      throw error;
    }
    resetSession();
  }, [resetSession]);

  const refreshUser = useCallback(async () => {
    const currentUser = await getCurrentUserRequest();
    setUser(currentUser);
  }, []);

  const value = useMemo(
    () => ({ user, initializing, login, logout, refreshUser }),
    [user, initializing, login, logout, refreshUser]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
