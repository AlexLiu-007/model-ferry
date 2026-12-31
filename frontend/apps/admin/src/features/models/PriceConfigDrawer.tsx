import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Drawer,
  Empty,
  Select,
  Space,
  Spin,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import { listBillingSchedules } from '../../api/billingSchedules';
import { listModelVersions } from '../../api/modelVersions';
import type { ModelAliasSummary } from '../../api/models';
import {
  fetchAllBillingItems,
  fetchAllPrices
} from '../../api/options';
import {
  createPrice,
  updatePrice,
  type ModelPriceSummary
} from '../../api/prices';
import { describeApiError, showApiError } from '../../app/feedback';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import { BillingPreviewDrawer } from './BillingPreviewDrawer';
import { PriceForm, type PriceFormValues } from './PriceForm';

interface PriceConfigDrawerProps {
  alias: ModelAliasSummary | null;
  onClose: () => void;
}

export function PriceConfigDrawer({
  alias,
  onClose
}: PriceConfigDrawerProps) {
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const [selectedPriceId, setSelectedPriceId] = useState<string | null>(null);
  const [selectedVersionId, setSelectedVersionId] = useState<string | null>(
    null
  );
  const [previewing, setPreviewing] = useState<ModelPriceSummary | null>(null);
  const aliasId = alias?.id ?? '';

  useEffect(() => {
    setSelectedPriceId(null);
    setSelectedVersionId(null);
    setPreviewing(null);
  }, [aliasId]);

  const versionsQuery = useQuery({
    queryKey: ['model-versions', aliasId],
    queryFn: () => listModelVersions(aliasId),
    enabled: alias !== null
  });

  const versions = versionsQuery.data?.items ?? [];
  const activeVersion =
    versions.find((version) => version.status === 'active') ?? null;
  const effectiveVersionId =
    selectedVersionId ??
    alias?.active_version_id ??
    activeVersion?.id ??
    undefined;
  const selectedVersion =
    versions.find((version) => version.id === effectiveVersionId) ?? null;
  const isInactiveVersion = selectedVersion
    ? selectedVersion.status !== 'active'
    : false;
  const hasNoVersions = versionsQuery.isSuccess && versions.length === 0;

  const versionOptions = versions.map((version) => ({
    label: `${version.version}（${version.status === 'active' ? '生效' : '停用'}）`,
    value: version.id
  }));
  if (
    effectiveVersionId &&
    !versionOptions.some((option) => option.value === effectiveVersionId)
  ) {
    const fallbackVersion = selectedVersion?.version ?? alias?.active_version;
    if (fallbackVersion) {
      versionOptions.unshift({
        label: `${fallbackVersion}（生效）`,
        value: effectiveVersionId
      });
    }
  }

  const pricesQuery = useQuery({
    queryKey: ['model-prices', 'alias', aliasId, effectiveVersionId],
    queryFn: () =>
      fetchAllPrices({
        aliasId,
        versionId: effectiveVersionId
      }),
    enabled: alias !== null && Boolean(effectiveVersionId)
  });

  const billingItemsQuery = useQuery({
    queryKey: ['billing-items', 'active-options'],
    queryFn: () => fetchAllBillingItems('active'),
    enabled: alias !== null
  });

  const schedulesQuery = useQuery({
    queryKey: ['billing-schedules'],
    queryFn: listBillingSchedules,
    enabled: alias !== null
  });

  const prices = pricesQuery.data?.items ?? [];
  const selectedPrice =
    prices.find((price) => price.id === selectedPriceId) ?? prices[0] ?? null;

  const saveMutation = useMutation({
    mutationFn: (values: PriceFormValues) => {
      const fields = {
        currency: values.currency,
        tier_scheme: values.tier_scheme,
        schedule_id: values.schedule_id,
        items: values.items
      };
      return selectedPrice
        ? updatePrice(selectedPrice.id, fields)
        : createPrice({
            alias_id: values.alias_id,
            version_id: effectiveVersionId,
            ...fields
          });
    }
  });

  const handleSubmit = async (values: PriceFormValues) => {
    try {
      await saveMutation.mutateAsync(values);
      notification.success({
        message: selectedPrice ? '模型价格已更新' : '模型价格已创建'
      });
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: ['model-prices'] }),
        queryClient.invalidateQueries({ queryKey: ['model-aliases'] }),
        queryClient.invalidateQueries({
          queryKey: ['model-versions', aliasId]
        })
      ]);
    } catch (error) {
      showApiError(
        notification,
        error,
        selectedPrice ? '更新模型价格失败' : '创建模型价格失败'
      );
    }
  };

  const pricesError = pricesQuery.isError
    ? describeApiError(pricesQuery.error, '加载模型价格失败')
    : null;
  const versionsError = versionsQuery.isError
    ? describeApiError(versionsQuery.error, '加载模型版本失败')
    : null;

  return (
    <>
      <Drawer
        open={alias !== null}
        placement="right"
        width={920}
        title={alias ? `价格配置 · ${alias.name}` : '价格配置'}
        onClose={onClose}
        destroyOnHidden
        extra={
          <Button
            disabled={!selectedPrice}
            onClick={() => setPreviewing(selectedPrice)}
          >
            价格试算
          </Button>
        }
      >
        <OptionsTruncatedHint
          truncated={
            (pricesQuery.data?.truncated ?? false) ||
            (billingItemsQuery.data?.truncated ?? false)
          }
        />
        {versionsError && (
          <Alert
            type="error"
            showIcon
            message={versionsError.message}
            description={versionsError.description}
            style={{ marginBottom: 12 }}
          />
        )}
        {pricesError && (
          <Alert
            type="error"
            showIcon
            message={pricesError.message}
            description={pricesError.description}
            style={{ marginBottom: 12 }}
          />
        )}
        {alias && hasNoVersions && (
          <Alert
            type="warning"
            showIcon
            message="该模型暂无版本，请先在版本管理中创建版本"
          />
        )}
        {alias && !hasNoVersions && (
          <>
            <Space style={{ marginBottom: 12 }} wrap>
              <Typography.Text strong>版本</Typography.Text>
              <Select
                style={{ width: 260 }}
                aria-label="选择版本"
                value={effectiveVersionId}
                loading={versionsQuery.isLoading}
                options={versionOptions}
                onChange={(value: string) => {
                  setSelectedVersionId(value);
                  setSelectedPriceId(null);
                  setPreviewing(null);
                }}
              />
            </Space>
            {isInactiveVersion && (
              <Alert
                type="warning"
                showIcon
                message="非生效版本，不影响线上"
                style={{ marginBottom: 12 }}
              />
            )}
            <Spin spinning={pricesQuery.isLoading}>
              {pricesQuery.isSuccess && prices.length === 0 && (
                <div style={{ marginBottom: 16 }}>
                  <Empty
                    image={Empty.PRESENTED_IMAGE_SIMPLE}
                    description="暂无模型价格"
                  />
                  <Typography.Paragraph
                    type="secondary"
                    style={{ textAlign: 'center' }}
                  >
                    填写下方表单为该版本创建价格
                  </Typography.Paragraph>
                </div>
              )}
              {prices.length > 1 && (
                <Space style={{ marginBottom: 12 }}>
                  <Typography.Text strong>选择价格</Typography.Text>
                  <Select
                    style={{ width: 280 }}
                    aria-label="选择价格"
                    value={selectedPrice?.id}
                    options={prices.map((price) => ({
                      label: `${price.version ?? ''} ${price.currency} · ${price.updated_at}`,
                      value: price.id
                    }))}
                    onChange={setSelectedPriceId}
                  />
                </Space>
              )}
              {pricesQuery.isSuccess && (
                <PriceForm
                  key={`${effectiveVersionId ?? 'all'}-${selectedPrice?.id ?? 'new-price'}`}
                  record={selectedPrice}
                  alias={alias}
                  billingItems={billingItemsQuery.data?.items ?? []}
                  schedules={schedulesQuery.data ?? []}
                  submitting={saveMutation.isPending}
                  onSubmit={handleSubmit}
                />
              )}
            </Spin>
          </>
        )}
      </Drawer>
      {previewing && (
        <BillingPreviewDrawer
          record={previewing}
          versionId={previewing.version_id ?? effectiveVersionId}
          onClose={() => setPreviewing(null)}
        />
      )}
    </>
  );
}
