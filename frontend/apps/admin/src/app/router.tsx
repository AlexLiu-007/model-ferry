import { Route, Routes } from 'react-router-dom';
import {
  PublicOnlyRoute,
  RequireAuth,
  RequireSuperAdmin
} from '../components/RouteGuards';
import { AdminUsersPage } from '../features/admin-users/AdminUsersPage';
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
