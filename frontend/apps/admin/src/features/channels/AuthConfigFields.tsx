import { Button, Divider, Form, Input, Select } from 'antd';
import {
  AUTH_PRESETS,
  AUTH_PRESET_OPTIONS,
  AUTH_TYPE_OPTIONS,
  type AuthConfigFormValues
} from './constants';

const HTTP_TOKEN_PATTERN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]*$/;
const NO_CRLF_PATTERN = /^[^\r\n]*$/;
const QUERY_NAME_PATTERN = /^[^&=#\s]+$/;

const hasControlCharacter = (value: string): boolean =>
  Array.from(value).some((character) => {
    const code = character.charCodeAt(0);
    return code < 0x20 || code === 0x7f;
  });

const uniqueNameRule = (label: string) => ({
  validator: async (_rule: unknown, items: AuthConfigFormValues['extra_headers']) => {
    const rows = items ?? [];
    if (rows.length > 20) {
      throw new Error(`${label}最多 20 项`);
    }
    const names = rows
      .map((row) => String(row?.name ?? '').trim().toLowerCase())
      .filter(Boolean);
    if (new Set(names).size !== names.length) {
      throw new Error(`${label}名称不能重复（不区分大小写）`);
    }
  }
});

const nameRules = (label: string) => [
  { required: true, whitespace: true, message: `请输入${label}名` },
  { max: 100, message: `${label}名不能超过 100 个字符` },
  { pattern: NO_CRLF_PATTERN, message: `${label}名不能包含换行符` }
];

const valueRules = (label: string) => [
  { required: true, whitespace: true, message: `请输入${label}值` },
  { max: 500, message: `${label}值不能超过 500 个字符` },
  { pattern: NO_CRLF_PATTERN, message: `${label}值不能包含换行符` }
];

interface AuthConfigFieldsProps {
  showPreset?: boolean;
  sectionTitle?: string;
}

export function AuthConfigFields({
  showPreset = false,
  sectionTitle = '认证配置'
}: AuthConfigFieldsProps) {
  const form = Form.useFormInstance<AuthConfigFormValues>();
  const authType = Form.useWatch('auth_type', form) ?? 'none';
  const needsHeader = authType === 'bearer' || authType === 'api_key_header';
  const needsQuery = authType === 'query';

  const applyPreset = (presetValue: string) => {
    const preset = AUTH_PRESETS.find((item) => item.value === presetValue);
    if (!preset) {
      return;
    }
    form.setFieldsValue({
      auth_type: preset.config.auth_type,
      auth_header_name: preset.config.auth_header_name ?? '',
      auth_value_prefix: preset.config.auth_value_prefix ?? '',
      auth_query_name: preset.config.auth_query_name ?? '',
      extra_headers: preset.config.extra_headers.map((item) => ({ ...item })),
      extra_query: preset.config.extra_query.map((item) => ({ ...item }))
    });
  };

  const renderExtraList = (
    name: 'extra_headers' | 'extra_query',
    label: string,
    ariaLabel: string
  ) => (
    <Form.List name={name} rules={[uniqueNameRule(label)]}>
      {(fields, { add, remove }, { errors }) => (
        <>
          {fields.map((field) => (
            <div
              key={field.key}
              style={{ display: 'flex', gap: 8, alignItems: 'flex-start' }}
            >
              <Form.Item
                preserve
                name={[field.name, 'name']}
                rules={nameRules(label)}
                style={{ flex: 1, marginBottom: 8 }}
              >
                <Input
                  maxLength={100}
                  aria-label={`${ariaLabel}名`}
                  placeholder={`${label}名`}
                />
              </Form.Item>
              <Form.Item
                preserve
                name={[field.name, 'value']}
                rules={valueRules(label)}
                style={{ flex: 2, marginBottom: 8 }}
              >
                <Input
                  maxLength={500}
                  aria-label={`${ariaLabel}值`}
                  placeholder={`${label}值`}
                />
              </Form.Item>
              <Button
                type="link"
                danger
                size="small"
                aria-label={`删除${label}`}
                onClick={() => remove(field.name)}
              >
                删除
              </Button>
            </div>
          ))}
          <Button
            type="dashed"
            block
            disabled={fields.length >= 20}
            onClick={() => add({ name: '', value: '' })}
          >
            添加{label}
          </Button>
          <Form.ErrorList errors={errors} />
        </>
      )}
    </Form.List>
  );

  return (
    <>
      <Divider orientation="left" plain>
        {sectionTitle}
      </Divider>
      {showPreset && (
        <Form.Item label="认证模板预设" name="preset" preserve>
          <Select
            aria-label="认证模板预设"
            options={AUTH_PRESET_OPTIONS}
            onChange={applyPreset}
          />
        </Form.Item>
      )}
      <Form.Item
        preserve
        label="认证类型"
        name="auth_type"
        rules={[{ required: true, message: '请选择认证类型' }]}
      >
        <Select aria-label="认证类型" options={AUTH_TYPE_OPTIONS} />
      </Form.Item>
      {needsHeader && (
        <>
          <Form.Item
            preserve
            label="认证 Header 名"
            name="auth_header_name"
            dependencies={['auth_type']}
            rules={[
              {
                validator: async (_rule, value) => {
                  if (!String(value ?? '').trim()) {
                    throw new Error('请输入认证 Header 名');
                  }
                }
              },
              { max: 100, message: '认证 Header 名不能超过 100 个字符' },
              {
                pattern: HTTP_TOKEN_PATTERN,
                message: '认证 Header 名只能使用 HTTP token 字符'
              }
            ]}
          >
            <Input
              maxLength={100}
              aria-label="认证 Header 名"
              placeholder="如 Authorization / x-api-key"
            />
          </Form.Item>
          <Form.Item
            preserve
            label="认证值前缀"
            name="auth_value_prefix"
            dependencies={['auth_type']}
            rules={[
              { max: 64, message: '认证值前缀不能超过 64 个字符' },
              {
                pattern: NO_CRLF_PATTERN,
                message: '认证值前缀不能包含换行符'
              }
            ]}
          >
            <Input
              maxLength={64}
              aria-label="认证值前缀"
              placeholder="如 Bearer , API Key Header 可留空"
            />
          </Form.Item>
        </>
      )}
      {needsQuery && (
        <Form.Item
          preserve
          label="认证 Query 名"
          name="auth_query_name"
          dependencies={['auth_type']}
          rules={[
            {
              validator: async (_rule, value) => {
                const name = String(value ?? '');
                if (!name.trim()) {
                  throw new Error('请输入认证 Query 名');
                }
                if (hasControlCharacter(name)) {
                  throw new Error('认证 Query 名不能包含控制字符');
                }
              }
            },
            { max: 64, message: '认证 Query 名不能超过 64 个字符' },
            {
              pattern: QUERY_NAME_PATTERN,
              message: '认证 Query 名不能包含 &、=、# 或空格'
            }
          ]}
        >
          <Input
            maxLength={64}
            aria-label="认证 Query 名"
            placeholder="如 key"
          />
        </Form.Item>
      )}
      {renderExtraList('extra_headers', '额外 Header', '额外 Header ')}
      {renderExtraList('extra_query', '额外 Query', '额外 Query ')}
    </>
  );
}
