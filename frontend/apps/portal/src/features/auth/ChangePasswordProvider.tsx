import { App } from 'antd';
import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
  type ReactNode
} from 'react';
import { useNavigate } from 'react-router-dom';
import { ChangePasswordModal } from '@model-ferry/shared-ui';
import { changePasswordRequest } from '../../api/auth';
import { showApiError } from '../../app/feedback';
import { useAuth } from '../../auth/useAuth';

interface ChangePasswordContextValue {
  openChangePassword: () => void;
}

const ChangePasswordContext =
  createContext<ChangePasswordContextValue | null>(null);

export const useChangePassword = (): ChangePasswordContextValue => {
  const context = useContext(ChangePasswordContext);
  if (!context) {
    throw new Error(
      'useChangePassword must be used inside ChangePasswordProvider'
    );
  }
  return context;
};

export function ChangePasswordProvider({ children }: { children: ReactNode }) {
  const { notification } = App.useApp();
  const { clearSession } = useAuth();
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  const openChangePassword = useCallback(() => {
    setOpen(true);
  }, []);

  const closeChangePassword = useCallback(() => {
    setOpen(false);
  }, []);

  const handleSubmit = async (
    currentPassword: string,
    newPassword: string
  ) => {
    setSubmitting(true);
    try {
      await changePasswordRequest({
        current_password: currentPassword,
        new_password: newPassword
      });
      notification.success({
        message: '密码修改成功',
        description: '请使用新密码重新登录'
      });
      setOpen(false);
      clearSession?.();
      navigate('/login', { replace: true });
    } catch (error) {
      showApiError(notification, error, '修改密码失败');
    } finally {
      setSubmitting(false);
    }
  };

  const value = useMemo(
    () => ({ openChangePassword }),
    [openChangePassword]
  );

  return (
    <ChangePasswordContext.Provider value={value}>
      {children}
      <ChangePasswordModal
        open={open}
        submitting={submitting}
        onCancel={closeChangePassword}
        onSubmit={handleSubmit}
      />
    </ChangePasswordContext.Provider>
  );
}
