import type { ReactNode } from 'react';

export interface AppLogoProps {
  collapsed?: boolean;
  className?: string;
}

export function AppLogo({ collapsed = false, className = '' }: AppLogoProps) {
  const classes = ['mf-logo', collapsed ? 'mf-logo--collapsed' : '', className]
    .filter(Boolean)
    .join(' ');
  return (
    <div className={classes} aria-label="ModelFerry">
      <span className="mf-logo__mark" aria-hidden="true">
        M
      </span>
      {!collapsed && <span className="mf-logo__wordmark">ModelFerry</span>}
    </div>
  );
}

export interface PageContainerProps {
  title: ReactNode;
  subtitle?: ReactNode;
  extra?: ReactNode;
  children: ReactNode;
}

export function PageContainer({
  title,
  subtitle,
  extra,
  children
}: PageContainerProps) {
  return (
    <section className="mf-page">
      <header className="mf-page__header">
        <div>
          <h1 className="mf-page__title">{title}</h1>
          {subtitle && <p className="mf-page__subtitle">{subtitle}</p>}
        </div>
        {extra && <div className="mf-page__extra">{extra}</div>}
      </header>
      <div className="mf-page__body">{children}</div>
    </section>
  );
}
