import { lazy } from 'react';
import { Navigate, Route, Routes } from 'react-router-dom';
import { PublicOnlyRoute, RequireAuth } from '../components/RouteGuards';
import { PortalLayout } from '../layouts/PortalLayout';
import { LoginPage } from '../pages/LoginPage';
import { NotFoundPage } from '../pages/NotFoundPage';
import { RegisterPage } from '../pages/RegisterPage';

const ProfilePage = lazy(() =>
  import('../pages/ProfilePage').then((module) => ({
    default: module.ProfilePage
  }))
);
const BillsPage = lazy(() =>
  import('../pages/BillsPage').then((module) => ({
    default: module.BillsPage
  }))
);
const KeysPage = lazy(() =>
  import('../pages/KeysPage').then((module) => ({
    default: module.KeysPage
  }))
);
const MembersPage = lazy(() =>
  import('../pages/MembersPage').then((module) => ({
    default: module.MembersPage
  }))
);
const ModelPlazaPage = lazy(() =>
  import('../pages/ModelPlazaPage').then((module) => ({
    default: module.ModelPlazaPage
  }))
);
const RechargePage = lazy(() =>
  import('../pages/RechargePage').then((module) => ({
    default: module.RechargePage
  }))
);
const RequestsPage = lazy(() =>
  import('../pages/RequestsPage').then((module) => ({
    default: module.RequestsPage
  }))
);
const UsagePage = lazy(() =>
  import('../pages/UsagePage').then((module) => ({
    default: module.UsagePage
  }))
);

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
