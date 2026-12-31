import { useQuery } from '@tanstack/react-query';
import { Alert, Drawer, Table, Tag, type TableProps } from 'antd';
import { useEffect, useState } from 'react';
import { formatDateTimeShanghai } from '@model-ferry/shared-utils';
import {
  listTenantLedgerRequest,
  type LedgerEntryRecord,
  type LedgerKind
} from '../../api/wallets';
import { describeApiError } from '../../app/feedback';
import { formatMoney } from '../../utils/money';
import {
  LEDGER_KIND_COLORS,
  LEDGER_KIND_LABELS,
  PAGE_SIZE_OPTIONS
} from './constants';

interface LedgerDrawerProps {
  open: boolean;
  tenantId: string | null;
  tenantName?: string;
  onClose: () => void;
}

export function LedgerDrawer({
  open,
  tenantId,
  tenantName,
  onClose
}: LedgerDrawerProps) {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  useEffect(() => {
    setPage(1);
  }, [tenantId, open]);

  const ledgerQuery = useQuery({
    queryKey: ['wallet-ledger', tenantId, page, pageSize],
    queryFn: () =>
      listTenantLedgerRequest(tenantId ?? '', page, pageSize),
    enabled: open && tenantId !== null
  });

  const columns: TableProps<LedgerEntryRecord>['columns'] = [
    {
      title: '时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 170,
      render: (value: string) => formatDateTimeShanghai(value, '--')
    },
    {
      title: '类型',
      dataIndex: 'kind',
      key: 'kind',
      width: 120,
      render: (value: LedgerKind) => (
        <Tag color={LEDGER_KIND_COLORS[value] ?? 'default'}>
          {LEDGER_KIND_LABELS[value] ?? value}
        </Tag>
      )
    },
    {
      title: '金额（元）',
      dataIndex: 'amount',
      key: 'amount',
      width: 110,
      render: (value: number) => formatMoney(value, 'CNY')
    },
    {
      title: '变动后余额（元）',
      dataIndex: 'balance_after',
      key: 'balance_after',
      width: 140,
      render: (value: number) => formatMoney(value, 'CNY')
    },
    {
      title: '幂等键',
      dataIndex: 'idempotency_key',
      key: 'idempotency_key',
      ellipsis: true
    },
    {
      title: '关联单号',
      dataIndex: 'ref_id',
      key: 'ref_id',
      render: (value: string | null) => value ?? '--'
    },
    {
      title: '操作者',
      key: 'operator',
      render: (_, record) =>
        record.operator_type
          ? `${record.operator_type}${record.operator_id ? `:${record.operator_id}` : ''}`
          : '--'
    },
    {
      title: '备注',
      dataIndex: 'note',
      key: 'note',
      render: (value: string) => value || '--'
    }
  ];

  const ledgerError = ledgerQuery.isError
    ? describeApiError(ledgerQuery.error, '加载账本流水失败')
    : null;

  return (
    <Drawer
      open={open}
      width={960}
      title={`账本流水${tenantName ? ` · ${tenantName}` : ''}（只读）`}
      onClose={onClose}
      destroyOnHidden
    >
      <Alert
        type="info"
        showIcon
        message="账本只追加不可修改，余额仅能通过账本流水变动"
        style={{ marginBottom: 16 }}
      />
      {ledgerError && (
        <Alert
          type="error"
          showIcon
          message={ledgerError.message}
          description={ledgerError.description}
          style={{ marginBottom: 16 }}
        />
      )}
      <Table<LedgerEntryRecord>
        rowKey="id"
        size="small"
        columns={columns}
        dataSource={ledgerQuery.data?.items ?? []}
        loading={ledgerQuery.isFetching}
        locale={{ emptyText: '暂无账本流水' }}
        pagination={{
          current: page,
          pageSize,
          total: ledgerQuery.data?.total ?? 0,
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
    </Drawer>
  );
}
