import { Route, Routes } from 'react-router-dom';
import {
  PublicOnlyRoute,
  RequireAuth,
  RequireSuperAdmin
} from '../components/RouteGuards';
import { AdminUsersPage } from '../features/admin-users/AdminUsersPage';
import { AuditLogsPage } from '../features/audit/AuditLogsPage';
import { BillingItemsPage } from '../features/billing/BillingItemsPage';
import { ChannelsPage } from '../features/channels/ChannelsPage';
import { ModelsPage } from '../features/models/ModelsPage';
import { RechargesPage } from '../features/recharges/RechargesPage';
import { RouteTargetsPage } from '../features/route-targets/RouteTargetsPage';
import { SettingsPage } from '../features/settings/SettingsPage';
import { TenantsPage } from '../features/tenants/TenantsPage';
import { UsageLogsPage } from '../features/usage/UsageLogsPage';
import { UsersPage } from '../features/users/UsersPage';
import { WalletsPage } from '../features/wallets/WalletsPage';
import { AdminLayout } from '../layouts/AdminLayout';
import { DashboardPage } from '../pages/DashboardPage';
import { LoginPage } from '../pages/LoginPage';
import { NotFoundPage } from '../pages/NotFoundPage';
import { PlaceholderPage } from '../pages/PlaceholderPage';
import { PLACEHOLDER_NAV_ITEMS } from './navigation';

export function AppRoutes() {
  return (
    <Routes>
      <Route element={<PublicOnlyRoute />}>
        <Route path="/login" element={<LoginPage />} />
      </Route>
      <Route element={<RequireAuth />}>
        <Route element={<AdminLayout />}>
          <Route index element={<DashboardPage />} />
          <Route
            path="/admin-users"
            element={
              <RequireSuperAdmin>
                <AdminUsersPage />
              </RequireSuperAdmin>
            }
          />
          <Route path="/tenants" element={<TenantsPage />} />
          <Route path="/users" element={<UsersPage />} />
          <Route path="/wallets" element={<WalletsPage />} />
          <Route path="/recharges" element={<RechargesPage />} />
          <Route path="/channels" element={<ChannelsPage />} />
          <Route path="/models" element={<ModelsPage />} />
          <Route path="/route-targets" element={<RouteTargetsPage />} />
          <Route path="/usage-logs" element={<UsageLogsPage />} />
          <Route path="/billing-items" element={<BillingItemsPage />} />
          <Route path="/audit-logs" element={<AuditLogsPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          {PLACEHOLDER_NAV_ITEMS.map((item) => (
            <Route
              key={item.path}
              path={item.path}
              element={<PlaceholderPage title={item.label} />}
            />
          ))}
          <Route path="*" element={<NotFoundPage />} />
        </Route>
      </Route>
    </Routes>
  );
}
