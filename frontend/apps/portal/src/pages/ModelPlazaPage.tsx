import { useQuery } from '@tanstack/react-query';
import { Alert, Card, Col, Empty, Row, Space, Spin, Tag, Typography } from 'antd';
import { PageContainer } from '@model-ferry/shared-ui';
import {
  listPortalModels,
  type PortalModel,
  type PortalModelModality,
  type ReasoningEffort
} from '../api/models';
import { describeApiError } from '../app/feedback';

const MODALITY_LABELS: Record<PortalModelModality, string> = {
  text: '文本',
  image: '图片',
  audio: '音频',
  video: '视频'
};

const REASONING_EFFORT_ORDER: ReasoningEffort[] = [
  'low',
  'medium',
  'high',
  'xhigh',
  'max'
];

function formatReasoningEfforts(
  efforts: readonly ReasoningEffort[] | undefined
): string {
  const selected = new Set(efforts ?? []);
  const ordered = REASONING_EFFORT_ORDER.filter((effort) =>
    selected.has(effort)
  );
  return ordered.length > 0 ? ordered.join('/') : '—';
}

function formatTokenCount(value: number | null | undefined): string {
  if (value === null || value === undefined) {
    return '—';
  }
  if (value >= 1_000_000) {
    return `${Number((value / 1_000_000).toFixed(2))}M`;
  }
  if (value >= 1_000) {
    return `${Number((value / 1_000).toFixed(1))}k`;
  }
  return String(value);
}

function ModalityTags({
  label,
  modalities
}: {
  label: string;
  modalities: PortalModelModality[] | undefined;
}) {
  const values: PortalModelModality[] =
    modalities && modalities.length > 0 ? modalities : ['text'];
  return (
    <Space size={[4, 4]} wrap>
      <Typography.Text type="secondary">{label}</Typography.Text>
      {values.map((modality) => (
        <Tag key={modality} color="blue">
          {MODALITY_LABELS[modality] ?? modality}
        </Tag>
      ))}
    </Space>
  );
}

export function ModelPlazaPage() {
  const modelsQuery = useQuery({
    queryKey: ['portal-models'],
    queryFn: listPortalModels
  });
  const models: PortalModel[] = modelsQuery.data?.items ?? [];
  const loadError = modelsQuery.isError
    ? describeApiError(modelsQuery.error, '加载模型广场失败')
    : null;

  return (
    <PageContainer
      title="模型广场"
      subtitle="查看平台已上架的可用模型及其能力信息"
    >
      {loadError && (
        <Alert
          type="error"
          showIcon
          message={loadError.message}
          description={loadError.description}
          style={{ marginBottom: 16 }}
        />
      )}
      <Spin spinning={modelsQuery.isLoading}>
        {!modelsQuery.isLoading && !loadError && models.length === 0 && (
          <Card className="portal-card">
            <Empty description="暂无已上架模型" />
          </Card>
        )}
        <Row gutter={[16, 16]}>
          {models.map((model) => (
            <Col xs={24} md={12} xl={8} key={model.id}>
              <Card className="portal-card" title={model.name}>
                <Space direction="vertical" size={8} style={{ width: '100%' }}>
                  <Typography.Text type="secondary">
                    归属方：{model.owned_by || '—'}
                  </Typography.Text>
                  <Typography.Paragraph style={{ marginBottom: 0 }}>
                    {model.description || '暂无描述'}
                  </Typography.Paragraph>
                  <ModalityTags
                    label="输入模态"
                    modalities={model.input_modalities}
                  />
                  <ModalityTags
                    label="输出模态"
                    modalities={model.output_modalities}
                  />
                  <Space size={[4, 4]} wrap>
                    <Tag
                      color={model.supports_structured_output ? 'gold' : 'default'}
                    >
                      结构化输出：
                      {model.supports_structured_output ? '支持' : '不支持'}
                    </Tag>
                    <Tag color={model.supports_tools ? 'purple' : 'default'}>
                      工具：{model.supports_tools ? '支持' : '不支持'}
                    </Tag>
                  </Space>
                  <Space size={[4, 4]} wrap>
                    <Tag color={model.thinking_enabled === false ? 'default' : 'cyan'}>
                      思考模式：{model.thinking_enabled === false ? '关闭' : '开启'}
                    </Tag>
                    <Tag>
                      推理强度：{formatReasoningEfforts(model.reasoning_efforts)}
                    </Tag>
                  </Space>
                  <Typography.Text>
                    最大上下文：
                    {formatTokenCount(model.max_context_tokens)}
                    {' · '}
                    最大输出：{formatTokenCount(model.max_output_tokens)}
                  </Typography.Text>
                </Space>
              </Card>
            </Col>
          ))}
        </Row>
      </Spin>
    </PageContainer>
  );
}
