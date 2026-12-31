import {
  fetchAllPages,
  type FetchAllResult,
  type PageResult
} from '@model-ferry/shared-http';
import type { BillingItemStatus, BillingItemSummary } from './billingItems';
import { listBillingItems } from './billingItems';
import {
  listChannelKeys,
  listChannels,
  type ChannelKeySummary,
  type ChannelSummary
} from './channels';
import { listModelAliases, type ModelAliasSummary } from './models';
import type { ModelPriceListParams, ModelPriceSummary } from './prices';
import { listPrices } from './prices';
import { listProviders, type ProviderSummary } from './providers';
import {
  listTenantsRequest,
  type TenantRecord
} from './tenants';
import {
  listUsageMappings,
  type UsageMappingSummary
} from './usageMappings';

export const FULL_OPTIONS_PAGE_SIZE = 100;
export const FULL_OPTIONS_MAX_ITEMS = 2000;

const loadAll = <T>(
  loader: (page: number, pageSize: number) => Promise<PageResult<T>>
): Promise<FetchAllResult<T>> =>
  fetchAllPages(loader, {
    pageSize: FULL_OPTIONS_PAGE_SIZE,
    maxItems: FULL_OPTIONS_MAX_ITEMS
  });

export const fetchAllTenants = (): Promise<FetchAllResult<TenantRecord>> =>
  loadAll((page, pageSize) => listTenantsRequest({ page, pageSize }));

export const fetchAllModelAliases = (): Promise<
  FetchAllResult<ModelAliasSummary>
> =>
  loadAll((page, pageSize) => listModelAliases({ page, pageSize }));

export const fetchAllChannels = (): Promise<
  FetchAllResult<ChannelSummary>
> => loadAll((page, pageSize) => listChannels({ page, pageSize }));

export const fetchAllChannelKeys = (
  channelId: string
): Promise<FetchAllResult<ChannelKeySummary>> =>
  loadAll((page, pageSize) =>
    listChannelKeys(channelId, { page, pageSize })
  );

export const fetchAllProviders = (): Promise<
  FetchAllResult<ProviderSummary>
> => loadAll((page, pageSize) => listProviders({ page, pageSize }));

export const fetchAllBillingItems = (
  status?: BillingItemStatus
): Promise<FetchAllResult<BillingItemSummary>> =>
  loadAll((page, pageSize) => listBillingItems({ page, pageSize, status }));

export const fetchAllUsageMappings = (
  itemCode: string
): Promise<FetchAllResult<UsageMappingSummary>> =>
  loadAll((page, pageSize) =>
    listUsageMappings({ itemCode, page, pageSize })
  );

export const fetchAllPrices = (
  params: Omit<ModelPriceListParams, 'page' | 'pageSize'> = {}
): Promise<FetchAllResult<ModelPriceSummary>> =>
  loadAll((page, pageSize) => listPrices({ ...params, page, pageSize }));
