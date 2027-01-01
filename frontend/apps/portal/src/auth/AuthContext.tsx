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
  getMeRequest,
  loginRequest,
  loginWithEmailCodeRequest,
  logoutRequest,
  type PortalLoginResult,
  type PortalMeTenant,
  type PortalMeUser
} from '../api/auth';
import { setUnauthorizedHandler } from '../api/http';
import { showApiError } from '../app/feedback';
import {
  clearStoredToken,
  getStoredToken,
  setStoredToken
} from './auth-storage';

export interface AuthContextValue {
  user: PortalMeUser | null;
  tenant: PortalMeTenant | null;
  initializing: boolean;
  login: (email: string, password: string) => Promise<void>;
  loginWithCode: (email: string, emailCode: string) => Promise<void>;
  logout: () => Promise<void>;
  refreshMe: () => Promise<void>;
  clearSession?: () => void;
}

export const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const { notification } = App.useApp();
  const [user, setUser] = useState<PortalMeUser | null>(null);
  const [tenant, setTenant] = useState<PortalMeTenant | null>(null);
  const [initializing, setInitializing] = useState(
    () => getStoredToken() !== null
  );

  const resetSession = useCallback(() => {
    clearStoredToken();
    setUser(null);
    setTenant(null);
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
    void getMeRequest()
      .then((me) => {
        if (active) {
          setUser(me.user);
          setTenant(me.tenant);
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

  const establishSession = useCallback(
    async (result: PortalLoginResult) => {
      queryClient.clear();
      setStoredToken(result.token);
      const me = await getMeRequest();
      setUser(me.user);
      setTenant(me.tenant);
    },
    [queryClient]
  );

  const login = useCallback(
    async (email: string, password: string) => {
      await establishSession(await loginRequest(email, password));
    },
    [establishSession]
  );

  const loginWithCode = useCallback(
    async (email: string, emailCode: string) => {
      await establishSession(await loginWithEmailCodeRequest(email, emailCode));
    },
    [establishSession]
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

  const refreshMe = useCallback(async () => {
    const me = await getMeRequest();
    setUser(me.user);
    setTenant(me.tenant);
  }, []);

  const value = useMemo(
    () => ({
      user,
      tenant,
      initializing,
      login,
      loginWithCode,
      logout,
      refreshMe,
      clearSession: resetSession
    }),
    [
      user,
      tenant,
      initializing,
      login,
      loginWithCode,
      logout,
      refreshMe,
      resetSession
    ]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
