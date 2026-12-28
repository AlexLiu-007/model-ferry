import { Navigate, Route, Routes } from 'react-router-dom';
import { PublicOnlyRoute, RequireAuth } from '../components/RouteGuards';
import { PortalLayout } from '../layouts/PortalLayout';
import { ProfilePage } from '../pages/ProfilePage';
import { BillsPage } from '../pages/BillsPage';
import { KeysPage } from '../pages/KeysPage';
import { LoginPage } from '../pages/LoginPage';
import { MembersPage } from '../pages/MembersPage';
import { ModelPlazaPage } from '../pages/ModelPlazaPage';
import { NotFoundPage } from '../pages/NotFoundPage';
import { RechargePage } from '../pages/RechargePage';
import { RegisterPage } from '../pages/RegisterPage';
import { RequestsPage } from '../pages/RequestsPage';
import { UsagePage } from '../pages/UsagePage';

export function AppRoutes() {
  return (
    <Routes>
      <Route element={<PublicOnlyRoute />}>
        <Route path="/login" element={<LoginPage />} />
        <Route path="/register" element={<RegisterPage />} />
      </Route>
      <Route element={<RequireAuth />}>
        <Route element={<PortalLayout />}>
          <Route index element={<Navigate to="/usage" replace />} />
          <Route path="/profile" element={<ProfilePage />} />
          <Route path="/members" element={<MembersPage />} />
          <Route path="/models" element={<ModelPlazaPage />} />
          <Route path="/keys" element={<KeysPage />} />
          <Route path="/recharge" element={<RechargePage />} />
          <Route path="/usage" element={<UsagePage />} />
          <Route path="/requests" element={<RequestsPage />} />
          <Route path="/bills" element={<BillsPage />} />
          <Route path="*" element={<NotFoundPage />} />
        </Route>
      </Route>
    </Routes>
  );
}
