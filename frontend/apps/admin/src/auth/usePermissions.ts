import { useMemo } from 'react';
import { getPermissionsForUser, ROLE_LABELS, type AdminPermission } from '../app/permissions';
import { useAuth } from './useAuth';

export const usePermissions = () => {
  const { user } = useAuth();
  const permissions = useMemo(() => getPermissionsForUser(user), [user]);
  return {
    can: (permission: AdminPermission) => permissions.has(permission),
    permissions,
    roleLabel: ROLE_LABELS[user?.role ?? ''] ?? user?.role ?? '—'
  };
};
