import { keepPreviousData, useQuery } from '@tanstack/react-query';
import {
  Alert,
  Button,
  Input,
  Select,
  Table,
  Tag,
  type TableProps
} from 'antd';
import { useMemo, useState } from 'react';
import { PageContainer } from '@model-ferry/shared-ui';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import { fetchAllTenants } from '../../api/options';
import {
  listWalletsRequest,
  type WalletRecord
} from '../../api/wallets';
import { describeApiError } from '../../app/feedback';
import { usePermissions } from '../../auth/usePermissions';
import { OptionsTruncatedHint } from '../../components/OptionsTruncatedHint';
import { formatMoney } from '../../utils/money';
import { tenantOptionLabel } from '../../utils/tenant';
import { AdjustWalletModal } from './AdjustWalletModal';
import { LedgerDrawer } from './LedgerDrawer';
import { CURRENCY_OPTIONS, PAGE_SIZE_OPTIONS } from './constants';

export function WalletsPage() {
  const { can } = usePermissions();
  const canAdjust = can('wallet:adjust');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [tenantId, setTenantId] = useState<string | undefined>(undefined);
  const [currency, setCurrency] = useState<string | undefined>(undefined);
  const [ledgerTarget, setLedgerTarget] = useState<WalletRecord | null>(null);
  const [adjustTarget, setAdjustTarget] = useState<WalletRecord | null>(null);

  const tenantsQuery = useQuery({
    queryKey: ['tenants', 'options'],
    queryFn: fetchAllTenants
  });

  const tenantOptions = useMemo(
    () =>
      (tenantsQuery.data?.items ?? []).map((tenant) => ({
        label: tenantOptionLabel(tenant),
        value: tenant.id
      })),
    [tenantsQuery.data]
  );

  const listQuery = useQuery({
    queryKey: ['wallets', page, pageSize, tenantId, currency],
    queryFn: () => listWalletsRequest({ page, pageSize, tenantId, currency }),
    placeholderData: keepPreviousData
  });

  const columns: TableProps<WalletRecord>['columns'] = [
    { title: '租户', dataIndex: 'tenant_name', key: 'tenant_name' },
    { title: '币种', dataIndex: 'currency', key: 'currency' },
    {
      title: '余额（元）',
      dataIndex: 'balance',
      key: 'balance',
      render: (value: number, record: WalletRecord) =>
        formatMoney(value, record.currency || 'CNY')
    },
    {
      title: '冻结（元）',
      dataIndex: 'frozen',
      key: 'frozen',
      render: (value: number, record: WalletRecord) =>
        formatMoney(value, record.currency || 'CNY')
    },
    {
      title: '信用额度（元）',
      dataIndex: 'credit_limit',
      key: 'credit_limit',
      render: (value: number, record: WalletRecord) =>
        formatMoney(value, record.currency || 'CNY')
    },
    {
      title: '版本',
      dataIndex: 'version',
      key: 'version',
      render: (value: number) => <Tag>{value}</Tag>
    },
    {
      title: '更新时间',
      dataIndex: 'updated_at',
      key: 'updated_at',
      render: (value: string) => formatDateTimeShanghai(value, '--')
    },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <>
          <Button
            type="link"
            size="small"
            onClick={() => setLedgerTarget(record)}
          >
            查看账本
          </Button>
          {canAdjust && (
            <Button
              type="link"
              size="small"
              onClick={() => setAdjustTarget(record)}
            >
              调账
            </Button>
          )}
        </>
      )
    }
  ];

  const listError = listQuery.isError
    ? describeApiError(listQuery.error, '加载钱包列表失败')
    : null;

  return (
    <PageContainer
      title="钱包"
      subtitle="租户钱包余额与账本流水查询（只读，余额仅通过账本变动）"
    >
      <div className="admin-users-toolbar">
        <Select
          allowClear
          showSearch
          optionFilterProp="label"
          value={tenantId}
          placeholder="所属租户"
          aria-label="按租户筛选钱包"
          options={tenantOptions}
          onChange={(value) => {
            setTenantId(value);
            setPage(1);
          }}
        />
        <Select
          allowClear
          value={currency}
          placeholder="币种"
          aria-label="按币种筛选钱包"
          options={CURRENCY_OPTIONS}
          onChange={(value) => {
            setCurrency(value);
            setPage(1);
          }}
        />
        <Input
          allowClear
          value={undefined}
          placeholder="余额只能通过账本变动"
          aria-label="钱包余额只读说明"
          disabled
        />
      </div>
      <OptionsTruncatedHint truncated={tenantsQuery.data?.truncated} />
      {listError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={listError.message}
          description={listError.description}
        />
      )}
      <Table<WalletRecord>
        rowKey="id"
        columns={columns}
        dataSource={listQuery.data?.items ?? []}
        loading={listQuery.isFetching}
        locale={{ emptyText: '暂无钱包' }}
        pagination={{
          current: page,
          pageSize,
          total: listQuery.data?.total ?? 0,
          showSizeChanger: true,
          pageSizeOptions: PAGE_SIZE_OPTIONS,
          showTotal: (total) => `共 ${total} 条`,
          onChange: (nextPage, nextPageSize) => {
            if (nextPageSize !== pageSize) {
              setPageSize(nextPageSize);
              setPage(1);
            } else {
              setPage(nextPage);
            }
          }
        }}
      />
      <LedgerDrawer
        open={ledgerTarget !== null}
        tenantId={ledgerTarget?.tenant_id ?? null}
        tenantName={ledgerTarget?.tenant_name}
        onClose={() => setLedgerTarget(null)}
      />
      <AdjustWalletModal
        open={adjustTarget !== null}
        wallet={adjustTarget}
        onClose={() => setAdjustTarget(null)}
      />
    </PageContainer>
  );
}
