import '@ant-design/v5-patch-for-react-19';
import { App as AntdApp, ConfigProvider, type ThemeConfig } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import dayjs from 'dayjs';
import 'dayjs/locale/zh-cn';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useState, type ReactNode } from 'react';
import { AuthProvider } from '../auth/AuthContext';

dayjs.locale('zh-cn');

const theme: ThemeConfig = {
  token: {
    colorPrimary: '#2563eb',
    colorInfo: '#2563eb',
    colorBgLayout: '#f3f6fb',
    colorText: '#172033',
    borderRadius: 10,
    borderRadiusLG: 16,
    fontFamily:
      '"Inter", "PingFang SC", "Microsoft YaHei", "Segoe UI", sans-serif'
  },
  components: {
    Layout: {
      siderBg: '#0d1b33',
      headerBg: '#ffffff',
      bodyBg: '#f3f6fb',
      headerHeight: 76,
      headerPadding: '0 28px'
    },
    Menu: {
      darkItemBg: '#0d1b33',
      darkSubMenuItemBg: '#0d1b33',
      darkItemColor: '#aebbd1',
      darkItemHoverColor: '#ffffff',
      darkItemHoverBg: 'rgba(255, 255, 255, 0.08)',
      darkItemSelectedBg: '#2563eb',
      darkItemSelectedColor: '#ffffff',
      itemBorderRadius: 10,
      itemMarginInline: 12,
      itemHeight: 44
    },
    Button: {
      controlHeightLG: 46
    }
  }
};

export const createAppQueryClient = (): QueryClient =>
  new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        refetchOnWindowFocus: false
      },
      mutations: {
        retry: false
      }
    }
  });

export interface AppProvidersProps {
  children: ReactNode;
  queryClient?: QueryClient;
}

export function AppProviders({ children, queryClient }: AppProvidersProps) {
  const [client] = useState(() => queryClient ?? createAppQueryClient());

  return (
    <ConfigProvider locale={zhCN} theme={theme}>
      <AntdApp>
        <QueryClientProvider client={client}>
          <AuthProvider>{children}</AuthProvider>
        </QueryClientProvider>
      </AntdApp>
    </ConfigProvider>
  );
}
