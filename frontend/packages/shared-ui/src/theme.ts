import type { ThemeConfig } from 'antd';

export const brandTokens = {
  primary: '#1677E8',
  secondary: '#36C5F0',
  navy: '#102B50',
  white: '#FFFFFF',
  background: '#F5F9FD',
  textSecondary: '#5B6B82',
  border: '#E3ECF7',
  borderStrong: '#D3E0F0',
  shadow: 'rgba(16, 43, 80, 0.08)',
  radius: 12,
  radiusLg: 16
} as const;

export const createBrandTheme = (): ThemeConfig => ({
  token: {
    colorPrimary: brandTokens.primary,
    colorInfo: brandTokens.secondary,
    colorLink: brandTokens.primary,
    colorText: brandTokens.navy,
    colorTextSecondary: brandTokens.textSecondary,
    colorTextTertiary: '#8494AA',
    colorBgBase: brandTokens.white,
    colorBgLayout: brandTokens.background,
    colorBgContainer: brandTokens.white,
    colorBorder: brandTokens.borderStrong,
    colorBorderSecondary: brandTokens.border,
    colorFillAlter: '#F7FAFE',
    borderRadius: brandTokens.radius,
    borderRadiusLG: brandTokens.radiusLg,
    borderRadiusSM: 8,
    controlHeight: 38,
    fontFamily:
      '"Inter", "PingFang SC", "Microsoft YaHei", "Segoe UI", sans-serif',
    boxShadowTertiary: `0 8px 24px ${brandTokens.shadow}`
  },
  components: {
    Layout: {
      siderBg: brandTokens.white,
      headerBg: brandTokens.white,
      bodyBg: brandTokens.background,
      headerHeight: 72,
      headerPadding: '0 24px'
    },
    Menu: {
      itemBg: 'transparent',
      subMenuItemBg: 'transparent',
      itemColor: '#3D4E66',
      itemHoverColor: brandTokens.primary,
      itemHoverBg: '#F5F9FD',
      itemSelectedBg: '#E8F2FE',
      itemSelectedColor: brandTokens.primary,
      itemActiveBg: '#DDEBFF',
      itemBorderRadius: 10,
      itemMarginInline: 12,
      itemMarginBlock: 4,
      itemHeight: 42,
      iconSize: 17,
      groupTitleColor: '#8494AA',
      groupTitleFontSize: 11,
      activeBarBorderWidth: 0
    },
    Button: {
      controlHeightLG: 46,
      primaryShadow: '0 8px 18px rgba(22, 119, 232, 0.24)',
      defaultShadow: 'none'
    },
    Card: {
      borderRadiusLG: brandTokens.radiusLg,
      colorBorderSecondary: brandTokens.border,
      paddingLG: 24
    },
    Input: {
      activeShadow: '0 0 0 3px rgba(22, 119, 232, 0.12)'
    },
    Modal: {
      borderRadiusLG: brandTokens.radiusLg
    },
    Tabs: {
      itemSelectedColor: brandTokens.primary,
      inkBarColor: brandTokens.primary
    },
    Table: {
      headerBg: '#EAF2FC',
      headerColor: '#3D4E66',
      headerSplitColor: 'transparent',
      rowHoverBg: '#EFF6FF',
      borderColor: brandTokens.border,
      headerBorderRadius: 12
    },
    Popover: {
      borderRadiusLG: brandTokens.radius,
      colorBorderSecondary: brandTokens.border
    },
    Breadcrumb: {
      itemColor: '#7B8CA3',
      lastItemColor: brandTokens.navy,
      linkColor: '#7B8CA3',
      linkHoverColor: brandTokens.primary,
      separatorColor: '#B4C2D4'
    }
  }
});
