import { ToolOutlined } from '@ant-design/icons';
import { Button, Result } from 'antd';
import { useNavigate } from 'react-router-dom';
import { PageContainer } from '@model-ferry/shared-ui';

export function PlaceholderPage({ title }: { title: string }) {
  const navigate = useNavigate();

  return (
    <PageContainer title={title} subtitle="功能模块规划中">
      <div className="placeholder-surface">
        <Result
          icon={<ToolOutlined aria-hidden="true" />}
          title="开发中"
          subTitle={`${title}模块正在建设中，敬请期待。`}
          extra={
            <Button type="primary" onClick={() => navigate('/')}>
              返回仪表盘
            </Button>
          }
        />
      </div>
    </PageContainer>
  );
}
