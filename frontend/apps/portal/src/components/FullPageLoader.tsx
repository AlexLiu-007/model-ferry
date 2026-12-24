import { Spin } from 'antd';

export function FullPageLoader() {
  return (
    <div className="full-page-loader" role="status" aria-label="正在加载">
      <Spin size="large" />
      <span>正在加载...</span>
    </div>
  );
}
