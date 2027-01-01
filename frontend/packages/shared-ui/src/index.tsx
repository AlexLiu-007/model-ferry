import type { ReactNode } from 'react';

export * from './changePassword';
export * from './chrome';
export * from './clipboard';
export * from './feedback';
export * from './passwordExpiry';
export * from './query';
export * from './sessionManager';
export * from './theme';
export * from './usageDroppedFields';
export * from './usageError';

export interface AppLogoProps {
  src: string;
  markSrc: string;
  collapsed?: boolean;
  alt?: string;
  className?: string;
}

export function AppLogo({
  src,
  markSrc,
  collapsed = false,
  alt = 'Model Ferry 模渡',
  className = ''
}: AppLogoProps) {
  const classes = ['mf-logo', collapsed ? 'mf-logo--collapsed' : '', className]
    .filter(Boolean)
    .join(' ');
  return (
    <span className={classes} role="img" aria-label={alt}>
      <img
        className="mf-logo__img"
        src={collapsed ? markSrc : src}
        alt=""
        draggable={false}
      />
    </span>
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
