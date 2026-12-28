import { Component, useEffect, type ErrorInfo, type ReactNode } from 'react';

export function useDocumentTitle(title: string): void {
  useEffect(() => {
    document.title = title;
  }, [title]);
}

export function SkipLink() {
  return (
    <a className="skip-link" href="#main-content">
      跳到主要内容
    </a>
  );
}

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { hasError: false };

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { hasError: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error('页面渲染异常', error, info);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="mf-error-boundary" role="alert">
          <h1>页面出现异常</h1>
          <p>请刷新页面重试；若问题持续存在，请联系平台管理员。</p>
          <button type="button" onClick={() => window.location.reload()}>
            刷新页面
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
