import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  App,
  Button,
  Card,
  Col,
  Form,
  Input,
  InputNumber,
  Popconfirm,
  Row,
  Space,
  Table,
  Typography,
  type TableProps
} from 'antd';
import { useEffect, useState } from 'react';
import {
  createHoliday,
  deleteHoliday,
  listHolidays,
  type HolidayRecord
} from '../../api/holidays';
import {
  DEFAULT_FX_PROVIDER_URL,
  FX_MANUAL_RATES_KEY,
  FX_MARKUP_KEY,
  FX_PROVIDER_URL_KEY,
  FX_REFRESH_SECONDS_KEY,
  FX_STALE_SECONDS_KEY,
  getSettings,
  patchSettings,
  type SettingsValues
} from '../../api/settings';
import { describeApiError, showApiError } from '../../app/feedback';
import { useAuth } from '../../auth/useAuth';

interface CurrencyBpRow {
  currency: string;
  bp: number | null;
}

interface ManualRateRow {
  currency: string;
  rate: number | null;
}

const parseJson = (value: unknown): unknown => {
  if (typeof value !== 'string') {
    return value;
  }
  try {
    return JSON.parse(value) as unknown;
  } catch {
    return undefined;
  }
};

const currencyCodeValid = (code: string): boolean => /^[A-Z]{3}$/.test(code);

export function FxSettingsTab() {
  const { user } = useAuth();
  const { notification } = App.useApp();
  const queryClient = useQueryClient();
  const isSuperAdmin = user?.role === 'super_admin';

  const [defaultBp, setDefaultBp] = useState<number | null>(200);
  const [currencyRows, setCurrencyRows] = useState<CurrencyBpRow[]>([]);
  const [providerUrl, setProviderUrl] = useState('');
  const [refreshSeconds, setRefreshSeconds] = useState<number | null>(600);
  const [staleSeconds, setStaleSeconds] = useState<number | null>(3600);
  const [manualRows, setManualRows] = useState<ManualRateRow[]>([]);
  const [formError, setFormError] = useState<string | null>(null);

  const [holidayDate, setHolidayDate] = useState('');
  const [holidayName, setHolidayName] = useState('');
  const [holidayError, setHolidayError] = useState<string | null>(null);

  const settingsQuery = useQuery({
    queryKey: ['settings'],
    queryFn: getSettings
  });

  const holidaysQuery = useQuery({
    queryKey: ['holidays', 'list'],
    queryFn: () => listHolidays({ page: 1, pageSize: 100 })
  });

  useEffect(() => {
    const items = settingsQuery.data?.items;
    if (!items) {
      return;
    }
    for (const item of items) {
      if (item.key === FX_MARKUP_KEY) {
        const parsed = parseJson(item.value);
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
          const markup = parsed as {
            default_bp?: unknown;
            by_currency?: unknown;
          };
          setDefaultBp(
            typeof markup.default_bp === 'number' ? markup.default_bp : 200
          );
          const byCurrency =
            markup.by_currency &&
            typeof markup.by_currency === 'object' &&
            !Array.isArray(markup.by_currency)
              ? (markup.by_currency as Record<string, unknown>)
              : {};
          setCurrencyRows(
            Object.entries(byCurrency).map(([currency, bp]) => ({
              currency,
              bp: typeof bp === 'number' ? bp : null
            }))
          );
        }
      } else if (item.key === FX_PROVIDER_URL_KEY) {
        setProviderUrl(typeof item.value === 'string' ? item.value : '');
      } else if (item.key === FX_REFRESH_SECONDS_KEY) {
        const value = Number(item.value);
        setRefreshSeconds(Number.isFinite(value) ? value : 600);
      } else if (item.key === FX_STALE_SECONDS_KEY) {
        const value = Number(item.value);
        setStaleSeconds(Number.isFinite(value) ? value : 3600);
      } else if (item.key === FX_MANUAL_RATES_KEY) {
        const parsed = parseJson(item.value);
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
          setManualRows(
            Object.entries(parsed as Record<string, unknown>).map(
              ([currency, rate]) => ({
                currency,
                rate: typeof rate === 'number' ? rate : null
              })
            )
          );
        }
      }
    }
  }, [settingsQuery.data]);

  const saveMutation = useMutation({
    mutationFn: (values: SettingsValues) => patchSettings(values)
  });

  const holidayCreateMutation = useMutation({
    mutationFn: (input: { date: string; name: string }) => createHoliday(input)
  });

  const holidayDeleteMutation = useMutation({
    mutationFn: (date: string) => deleteHoliday(date)
  });

  const invalidateHolidays = async () => {
    await queryClient.invalidateQueries({ queryKey: ['holidays'] });
  };

  const handleSave = async () => {
    const byCurrency: Record<string, number> = {};
    for (let index = 0; index < currencyRows.length; index += 1) {
      const row = currencyRows[index];
      const code = row.currency.trim().toUpperCase();
      if (!currencyCodeValid(code)) {
        setFormError(
          `分币种覆盖第 ${index + 1} 行币种需为 3 位大写字母`
        );
        return;
      }
      if (Object.prototype.hasOwnProperty.call(byCurrency, code)) {
        setFormError(`分币种覆盖币种不能重复：${code}`);
        return;
      }
      if (
        row.bp === null ||
        !Number.isInteger(row.bp) ||
        row.bp < 0 ||
        row.bp > 100000
      ) {
        setFormError(
          `分币种覆盖第 ${index + 1} 行加价 bp 需为 0 到 100000 的整数`
        );
        return;
      }
      byCurrency[code] = row.bp;
    }
    if (
      defaultBp === null ||
      !Number.isInteger(defaultBp) ||
      defaultBp < 0 ||
      defaultBp > 100000
    ) {
      setFormError('默认加价 bp 需为 0 到 100000 的整数');
      return;
    }

    const trimmedUrl = providerUrl.trim();
    if (
      trimmedUrl &&
      (trimmedUrl.length > 255 || !/^https?:\/\/\S+$/.test(trimmedUrl))
    ) {
      setFormError('汇率源 URL 需为 http(s) URL 且不超过 255 个字符');
      return;
    }
    if (
      refreshSeconds === null ||
      !Number.isInteger(refreshSeconds) ||
      refreshSeconds < 60
    ) {
      setFormError('刷新周期需为不小于 60 的整数秒');
      return;
    }
    if (
      staleSeconds === null ||
      !Number.isInteger(staleSeconds) ||
      staleSeconds < refreshSeconds
    ) {
      setFormError('过期阈值需为不小于刷新周期的整数秒');
      return;
    }

    const manualRates: Record<string, number> = {};
    for (let index = 0; index < manualRows.length; index += 1) {
      const row = manualRows[index];
      const code = row.currency.trim().toUpperCase();
      if (!currencyCodeValid(code)) {
        setFormError(`手动汇率第 ${index + 1} 行币种需为 3 位大写字母`);
        return;
      }
      if (Object.prototype.hasOwnProperty.call(manualRates, code)) {
        setFormError(`手动汇率币种不能重复：${code}`);
        return;
      }
      if (row.rate === null || !Number.isFinite(row.rate) || row.rate <= 0) {
        setFormError(`手动汇率第 ${index + 1} 行汇率需为正数`);
        return;
      }
      manualRates[code] = row.rate;
    }

    setFormError(null);
    try {
      await saveMutation.mutateAsync({
        [FX_MARKUP_KEY]: { default_bp: defaultBp, by_currency: byCurrency },
        [FX_PROVIDER_URL_KEY]: trimmedUrl,
        [FX_REFRESH_SECONDS_KEY]: refreshSeconds,
        [FX_STALE_SECONDS_KEY]: staleSeconds,
        [FX_MANUAL_RATES_KEY]: manualRates
      });
      notification.success({ message: '汇率与计费设置已保存' });
      await queryClient.invalidateQueries({ queryKey: ['settings'] });
    } catch (error) {
      showApiError(notification, error, '保存汇率与计费设置失败');
    }
  };

  const handleCreateHoliday = async () => {
    const date = holidayDate.trim();
    const name = holidayName.trim();
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
      setHolidayError('节假日日期格式需为 YYYY-MM-DD');
      return;
    }
    if (!name) {
      setHolidayError('请输入节假日名称');
      return;
    }
    setHolidayError(null);
    try {
      await holidayCreateMutation.mutateAsync({ date, name });
      notification.success({ message: '节假日已添加' });
      setHolidayDate('');
      setHolidayName('');
      await invalidateHolidays();
    } catch (error) {
      showApiError(notification, error, '添加节假日失败');
    }
  };

  const handleDeleteHoliday = async (record: HolidayRecord) => {
    try {
      await holidayDeleteMutation.mutateAsync(record.date);
      notification.success({ message: '节假日已删除' });
      await invalidateHolidays();
    } catch (error) {
      showApiError(notification, error, '删除节假日失败');
    }
  };

  const holidayColumns: TableProps<HolidayRecord>['columns'] = [
    { title: '日期', dataIndex: 'date', key: 'date' },
    { title: '名称', dataIndex: 'name', key: 'name' },
    { title: '时区', dataIndex: 'timezone', key: 'timezone' },
    {
      title: '操作',
      key: 'actions',
      render: (_, record) => (
        <Popconfirm
          title={`确认删除节假日 ${record.date}？`}
          okText="删除"
          cancelText="取消"
          okButtonProps={{ danger: true }}
          disabled={!isSuperAdmin}
          onConfirm={() => handleDeleteHoliday(record)}
        >
          <Button type="link" size="small" danger disabled={!isSuperAdmin}>
            删除
          </Button>
        </Popconfirm>
      )
    }
  ];

  const settingsError = settingsQuery.isError
    ? describeApiError(settingsQuery.error, '加载系统设置失败')
    : null;
  const holidaysError = holidaysQuery.isError
    ? describeApiError(holidaysQuery.error, '加载节假日列表失败')
    : null;

  return (
    <div className="settings-basic">
      {settingsError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={settingsError.message}
          description={settingsError.description}
        />
      )}
      {!isSuperAdmin && (
        <Typography.Paragraph
          className="settings-permission-note"
          type="secondary"
        >
          仅超级管理员可修改
        </Typography.Paragraph>
      )}
      {formError && (
        <Alert
          className="admin-users-error"
          type="error"
          showIcon
          message={formError}
          style={{ marginBottom: 12 }}
        />
      )}
      <Form layout="vertical" className="settings-form">
        <Card size="small" title="汇率换算加价（fx_markup）" style={{ marginBottom: 16 }}>
          <Form.Item label="默认加价（bp）" extra="万分比，200 = 2%">
            <InputNumber
              style={{ width: 240 }}
              precision={0}
              value={defaultBp}
              disabled={!isSuperAdmin}
              onChange={(value) => setDefaultBp(value)}
              aria-label="加价默认 bp"
            />
          </Form.Item>
          {currencyRows.map((row, index) => (
            <Row gutter={8} key={index} style={{ marginBottom: 8 }}>
              <Col span={8}>
                <Input
                  value={row.currency}
                  maxLength={3}
                  disabled={!isSuperAdmin}
                  onChange={(event) =>
                    setCurrencyRows((current) =>
                      current.map((item, idx) =>
                        idx === index
                          ? { ...item, currency: event.target.value }
                          : item
                      )
                    )
                  }
                  placeholder="币种（如 USD）"
                  aria-label={`分币种覆盖币种 ${index + 1}`}
                />
              </Col>
              <Col span={8}>
                <InputNumber
                  style={{ width: '100%' }}
                  precision={0}
                  value={row.bp}
                  disabled={!isSuperAdmin}
                  onChange={(value) =>
                    setCurrencyRows((current) =>
                      current.map((item, idx) =>
                        idx === index ? { ...item, bp: value } : item
                      )
                    )
                  }
                  aria-label={`分币种覆盖 bp ${index + 1}`}
                  placeholder="bp"
                />
              </Col>
              <Col span={8}>
                <Button
                  danger
                  disabled={!isSuperAdmin}
                  onClick={() =>
                    setCurrencyRows((current) =>
                      current.filter((_, idx) => idx !== index)
                    )
                  }
                  aria-label={`移除币种覆盖 ${index + 1}`}
                >
                  移除
                </Button>
              </Col>
            </Row>
          ))}
          {isSuperAdmin && (
            <Button
              size="small"
              onClick={() =>
                setCurrencyRows((current) => [
                  ...current,
                  { currency: '', bp: null }
                ])
              }
            >
              添加币种覆盖
            </Button>
          )}
        </Card>

        <Card size="small" title="汇率源与刷新" style={{ marginBottom: 16 }}>
          <Form.Item
            label="汇率源 URL"
            extra={`默认 ${DEFAULT_FX_PROVIDER_URL}（免费 USD 基准 rates JSON）；http(s) URL，留空表示未配置`}
          >
            <Input
              value={providerUrl}
              maxLength={255}
              disabled={!isSuperAdmin}
              onChange={(event) => setProviderUrl(event.target.value)}
              placeholder={DEFAULT_FX_PROVIDER_URL}
              aria-label="汇率源 URL"
            />
          </Form.Item>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item label="刷新周期（秒）" extra="最小 60 秒">
                <InputNumber
                  style={{ width: '100%' }}
                  precision={0}
                  value={refreshSeconds}
                  disabled={!isSuperAdmin}
                  onChange={(value) => setRefreshSeconds(value)}
                  aria-label="刷新周期（秒）"
                />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item label="过期阈值（秒）" extra="不得小于刷新周期">
                <InputNumber
                  style={{ width: '100%' }}
                  precision={0}
                  value={staleSeconds}
                  disabled={!isSuperAdmin}
                  onChange={(value) => setStaleSeconds(value)}
                  aria-label="过期阈值（秒）"
                />
              </Form.Item>
            </Col>
          </Row>
        </Card>

        <Card size="small" title="手动汇率覆盖（fx_manual_rates）" style={{ marginBottom: 16 }}>
          {manualRows.length === 0 && (
            <Typography.Paragraph type="secondary">
              暂无手动覆盖汇率
            </Typography.Paragraph>
          )}
          {manualRows.map((row, index) => (
            <Row gutter={8} key={index} style={{ marginBottom: 8 }}>
              <Col span={8}>
                <Input
                  value={row.currency}
                  maxLength={3}
                  disabled={!isSuperAdmin}
                  onChange={(event) =>
                    setManualRows((current) =>
                      current.map((item, idx) =>
                        idx === index
                          ? { ...item, currency: event.target.value }
                          : item
                      )
                    )
                  }
                  placeholder="币种（如 USD）"
                  aria-label={`手动汇率币种 ${index + 1}`}
                />
              </Col>
              <Col span={8}>
                <InputNumber
                  style={{ width: '100%' }}
                  value={row.rate}
                  disabled={!isSuperAdmin}
                  onChange={(value) =>
                    setManualRows((current) =>
                      current.map((item, idx) =>
                        idx === index ? { ...item, rate: value } : item
                      )
                    )
                  }
                  aria-label={`手动汇率值 ${index + 1}`}
                  placeholder="如 7.1"
                />
              </Col>
              <Col span={8}>
                <Button
                  danger
                  disabled={!isSuperAdmin}
                  onClick={() =>
                    setManualRows((current) =>
                      current.filter((_, idx) => idx !== index)
                    )
                  }
                  aria-label={`移除手动汇率 ${index + 1}`}
                >
                  移除
                </Button>
              </Col>
            </Row>
          ))}
          {isSuperAdmin && (
            <Button
              size="small"
              onClick={() =>
                setManualRows((current) => [
                  ...current,
                  { currency: '', rate: null }
                ])
              }
            >
              添加手动汇率
            </Button>
          )}
        </Card>

        {isSuperAdmin && (
          <Button
            type="primary"
            loading={saveMutation.isPending}
            onClick={() => void handleSave()}
          >
            保存汇率设置
          </Button>
        )}

        <Card
          size="small"
          title="节假日日历"
          style={{ marginTop: 24 }}
        >
          {holidaysError && (
            <Alert
              type="error"
              showIcon
              message={holidaysError.message}
              description={holidaysError.description}
              style={{ marginBottom: 12 }}
            />
          )}
          {holidayError && (
            <Alert
              type="error"
              showIcon
              message={holidayError}
              style={{ marginBottom: 12 }}
            />
          )}
          <Space style={{ marginBottom: 12 }} wrap>
            <Input
              value={holidayDate}
              maxLength={10}
              disabled={!isSuperAdmin}
              onChange={(event) => setHolidayDate(event.target.value)}
              placeholder="YYYY-MM-DD"
              aria-label="节假日日期"
              style={{ width: 160 }}
            />
            <Input
              value={holidayName}
              maxLength={64}
              disabled={!isSuperAdmin}
              onChange={(event) => setHolidayName(event.target.value)}
              placeholder="节假日名称"
              aria-label="节假日名称"
              style={{ width: 200 }}
            />
            <Button
              type="primary"
              disabled={!isSuperAdmin}
              loading={holidayCreateMutation.isPending}
              onClick={() => void handleCreateHoliday()}
            >
              新增节假日
            </Button>
          </Space>
          <Table<HolidayRecord>
            rowKey="date"
            size="small"
            columns={holidayColumns}
            dataSource={holidaysQuery.data?.items ?? []}
            loading={holidaysQuery.isFetching}
            locale={{ emptyText: '暂无节假日' }}
            pagination={false}
          />
        </Card>
      </Form>
    </div>
  );
}
