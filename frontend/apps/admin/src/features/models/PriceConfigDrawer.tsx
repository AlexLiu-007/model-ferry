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
import { listBillingItems } from '../../api/billingItems';
import { listBillingSchedules } from '../../api/billingSchedules';
import type { ModelAliasSummary } from '../../api/models';
import {
  createPrice,
  listPrices,
  updatePrice,
  type ModelPriceSummary
} from '../../api/prices';
import { describeApiError, showApiError } from '../../app/feedback';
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
  const [previewing, setPreviewing] = useState<ModelPriceSummary | null>(null);
  const aliasId = alias?.id ?? '';

  useEffect(() => {
    setSelectedPriceId(null);
    setPreviewing(null);
  }, [aliasId]);

  const pricesQuery = useQuery({
    queryKey: ['model-prices', 'alias', aliasId],
    queryFn: () => listPrices({ aliasId, page: 1, pageSize: 100 }),
    enabled: alias !== null
  });

  const billingItemsQuery = useQuery({
    queryKey: ['billing-items', 'active-options'],
    queryFn: () =>
      listBillingItems({ page: 1, pageSize: 100, status: 'active' }),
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
      const body = {
        currency: values.currency,
        tier_scheme: values.tier_scheme,
        schedule_id: values.schedule_id,
        items: values.items
      };
      return selectedPrice
        ? updatePrice(selectedPrice.id, body)
        : createPrice({ alias_id: values.alias_id, ...body });
    }
  });

  const handleSubmit = async (values: PriceFormValues) => {
    try {
      await saveMutation.mutateAsync(values);
      notification.success({
        message: selectedPrice ? '模型价格已更新' : '模型价格已创建'
      });
      await queryClient.invalidateQueries({ queryKey: ['model-prices'] });
      await queryClient.invalidateQueries({ queryKey: ['model-aliases'] });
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
        {pricesError && (
          <Alert
            type="error"
            showIcon
            message={pricesError.message}
            description={pricesError.description}
            style={{ marginBottom: 12 }}
          />
        )}
        {alias && (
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
                  填写下方表单为该模型创建价格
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
                    label: `${price.currency} · ${price.updated_at}`,
                    value: price.id
                  }))}
                  onChange={setSelectedPriceId}
                />
              </Space>
            )}
            {pricesQuery.isSuccess && (
              <PriceForm
                key={selectedPrice?.id ?? 'new-price'}
                record={selectedPrice}
                alias={alias}
                billingItems={billingItemsQuery.data?.items ?? []}
                schedules={schedulesQuery.data ?? []}
                submitting={saveMutation.isPending}
                onSubmit={handleSubmit}
              />
            )}
          </Spin>
        )}
      </Drawer>
      {previewing && (
        <BillingPreviewDrawer
          record={previewing}
          onClose={() => setPreviewing(null)}
        />
      )}
    </>
  );
}
