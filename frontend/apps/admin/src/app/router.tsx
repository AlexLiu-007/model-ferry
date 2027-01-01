import { lazy } from 'react';
import { Navigate, Route, Routes } from 'react-router-dom';
import {
  PublicOnlyRoute,
  RequireAuth,
  RequirePermission,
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
const ProvidersPage = lazy(() =>
  import('../features/channels/ProvidersPage').then((module) => ({
    default: module.ProvidersPage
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
const TenantRateLimitsPage = lazy(() =>
  import('../features/discounts/TenantRateLimitsPage').then((module) => ({
    default: module.TenantRateLimitsPage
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
const SystemHealthPage = lazy(() =>
  import('../features/system/SystemHealthPage').then((module) => ({
    default: module.SystemHealthPage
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
          <Route
            index
            element={
              <RequirePermission permission="usage:read">
                <DashboardPage />
              </RequirePermission>
            }
          />
          <Route
            path="/admin-users"
            element={
              <RequireSuperAdmin>
                <AdminUsersPage />
              </RequireSuperAdmin>
            }
          />
          <Route
            path="/tenants"
            element={
              <RequirePermission permission="tenant:read">
                <TenantsPage />
              </RequirePermission>
            }
          />
          <Route path="/users" element={<Navigate to="/tenants" replace />} />
          <Route
            path="/wallets"
            element={
              <RequirePermission permission="wallet:read">
                <WalletsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/recharges"
            element={
              <RequirePermission permission="recharge:read">
                <RechargesPage />
              </RequirePermission>
            }
          />
          <Route
            path="/billing-reports"
            element={
              <RequirePermission permission="billing_report:read">
                <BillingReportsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/channels"
            element={
              <RequirePermission permission="channel:read">
                <ChannelsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/providers"
            element={
              <RequirePermission permission="provider:read">
                <ProvidersPage />
              </RequirePermission>
            }
          />
          <Route
            path="/models"
            element={
              <RequirePermission permission="model:read">
                <ModelsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/route-targets"
            element={
              <RequirePermission permission="route_target:read">
                <RouteTargetsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/tenant-discounts"
            element={
              <RequirePermission permission="tenant_discount:read">
                <TenantDiscountsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/fx-settings"
            element={
              <RequirePermission permission="fx:read">
                <FxSettingsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/billing-schedules"
            element={
              <RequirePermission permission="schedule:read">
                <BillingSchedulesPage />
              </RequirePermission>
            }
          />
          <Route
            path="/tenant-rate-limits"
            element={
              <RequirePermission permission="tenant_rate_limit:read">
                <TenantRateLimitsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/usage-logs"
            element={
              <RequirePermission permission="usage:read">
                <UsageLogsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/billing-items"
            element={
              <RequirePermission permission="billing_item:read">
                <BillingItemsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/audit-logs"
            element={
              <RequirePermission permission="audit:read">
                <AuditLogsPage />
              </RequirePermission>
            }
          />
          <Route
            path="/system-health"
            element={
              <RequireSuperAdmin>
                <SystemHealthPage />
              </RequireSuperAdmin>
            }
          />
          <Route
            path="/settings"
            element={
              <RequirePermission permission="config:read">
                <SettingsPage />
              </RequirePermission>
            }
          />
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
