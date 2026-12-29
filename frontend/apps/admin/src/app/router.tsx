import { lazy } from 'react';
import { Navigate, Route, Routes } from 'react-router-dom';
import {
  PublicOnlyRoute,
  RequireAuth,
  RequireSuperAdmin
} from '../components/RouteGuards';
import { AdminLayout } from '../layouts/AdminLayout';
import { LoginPage } from '../pages/LoginPage';
import { NotFoundPage } from '../pages/NotFoundPage';
import { PlaceholderPage } from '../pages/PlaceholderPage';
import { PLACEHOLDER_NAV_ITEMS } from './navigation';

const DashboardPage = lazy(() =>
  import('../pages/DashboardPage').then((module) => ({
    default: module.DashboardPage
  }))
);
const AdminUsersPage = lazy(() =>
  import('../features/admin-users/AdminUsersPage').then((module) => ({
    default: module.AdminUsersPage
  }))
);
const AuditLogsPage = lazy(() =>
  import('../features/audit/AuditLogsPage').then((module) => ({
    default: module.AuditLogsPage
  }))
);
const BillingItemsPage = lazy(() =>
  import('../features/billing/BillingItemsPage').then((module) => ({
    default: module.BillingItemsPage
  }))
);
const ChannelsPage = lazy(() =>
  import('../features/channels/ChannelsPage').then((module) => ({
    default: module.ChannelsPage
  }))
);
const ModelsPage = lazy(() =>
  import('../features/models/ModelsPage').then((module) => ({
    default: module.ModelsPage
  }))
);
const RechargesPage = lazy(() =>
  import('../features/recharges/RechargesPage').then((module) => ({
    default: module.RechargesPage
  }))
);
const TenantDiscountsPage = lazy(() =>
  import('../features/discounts/TenantDiscountsPage').then((module) => ({
    default: module.TenantDiscountsPage
  }))
);
const FxSettingsPage = lazy(() =>
  import('../features/discounts/FxSettingsPage').then((module) => ({
    default: module.FxSettingsPage
  }))
);
const BillingSchedulesPage = lazy(() =>
  import('../features/discounts/BillingSchedulesPage').then((module) => ({
    default: module.BillingSchedulesPage
  }))
);
const BillingReportsPage = lazy(() =>
  import('../features/usage/BillingReportsPage').then((module) => ({
    default: module.BillingReportsPage
  }))
);
const RouteTargetsPage = lazy(() =>
  import('../features/route-targets/RouteTargetsPage').then((module) => ({
    default: module.RouteTargetsPage
  }))
);
const SettingsPage = lazy(() =>
  import('../features/settings/SettingsPage').then((module) => ({
    default: module.SettingsPage
  }))
);
const TenantsPage = lazy(() =>
  import('../features/tenants/TenantsPage').then((module) => ({
    default: module.TenantsPage
  }))
);
const UsageLogsPage = lazy(() =>
  import('../features/usage/UsageLogsPage').then((module) => ({
    default: module.UsageLogsPage
  }))
);
const WalletsPage = lazy(() =>
  import('../features/wallets/WalletsPage').then((module) => ({
    default: module.WalletsPage
  }))
);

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
          <Route path="/users" element={<Navigate to="/tenants" replace />} />
          <Route path="/wallets" element={<WalletsPage />} />
          <Route path="/recharges" element={<RechargesPage />} />
          <Route path="/billing-reports" element={<BillingReportsPage />} />
          <Route path="/channels" element={<ChannelsPage />} />
          <Route path="/models" element={<ModelsPage />} />
          <Route path="/route-targets" element={<RouteTargetsPage />} />
          <Route
            path="/tenant-discounts"
            element={<TenantDiscountsPage />}
          />
          <Route path="/fx-settings" element={<FxSettingsPage />} />
          <Route
            path="/billing-schedules"
            element={<BillingSchedulesPage />}
          />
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
