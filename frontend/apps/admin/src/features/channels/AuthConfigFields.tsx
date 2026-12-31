import { Button, Divider, Form, Input, Select } from 'antd';
import type { AuthType } from '../../api/channels';
import { formHelp } from '../../components/formHelp';
import { AUTH_TYPE_OPTIONS, type AuthConfigFormValues } from './constants';

const HTTP_TOKEN_PATTERN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]*$/;
const NO_CRLF_PATTERN = /^[^\r\n]*$/;

const SERVICE_ACCOUNT_HELP =
  'Service Account 私钥请配置在渠道密钥池中：粘贴完整 Service Account JSON（含 client_email/private_key），或粘贴 PEM 私钥并填写下方邮箱。网关将自动签发 JWT 换取 OAuth2 access token 并缓存续期，无需手工填写 Bearer Token。';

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
  sectionTitle?: string;
}

export function AuthConfigFields({
  sectionTitle = '认证配置'
}: AuthConfigFieldsProps) {
  const form = Form.useFormInstance<AuthConfigFormValues>();
  const authType = Form.useWatch('auth_type', form) ?? 'none';
  const needsHeader =
    authType === 'bearer' ||
    authType === 'api_key_header' ||
    authType === 'service_account';
  const isServiceAccount = authType === 'service_account';

  const handleAuthTypeChange = (value: AuthType) => {
    if (value !== 'bearer' && value !== 'service_account') {
      return;
    }
    const current = form.getFieldsValue();
    if (!String(current.auth_header_name ?? '').trim()) {
      form.setFieldsValue({ auth_header_name: 'Authorization' });
    }
    if (!String(current.auth_value_prefix ?? '')) {
      form.setFieldsValue({ auth_value_prefix: 'Bearer ' });
    }
  };

  const renderExtraList = (
    label: string,
    ariaLabel: string
  ) => (
    <Form.List name="extra_headers" rules={[uniqueNameRule(label)]}>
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
      <Form.Item
        preserve
        label="认证类型"
        name="auth_type"
        tooltip={
          isServiceAccount ? formHelp(SERVICE_ACCOUNT_HELP, 460) : undefined
        }
        rules={[{ required: true, message: '请选择认证类型' }]}
      >
        <Select
          aria-label="认证类型"
          options={AUTH_TYPE_OPTIONS}
          onChange={handleAuthTypeChange}
        />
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
      {isServiceAccount && (
        <>
          <Form.Item
            preserve
            label="Service Account 邮箱（可选）"
            name="service_account_email"
            dependencies={['auth_type']}
            rules={[
              { max: 320, message: 'Service Account 邮箱不能超过 320 个字符' },
              {
                validator: async (_rule, value) => {
                  const email = String(value ?? '').trim();
                  if (email && !/^[^\s@]+@[^\s@]+$/.test(email)) {
                    throw new Error('请输入合法的 Service Account 邮箱');
                  }
                }
              }
            ]}
            tooltip={formHelp(
              '使用完整 Service Account JSON 时可留空（自动取 client_email）；使用 PEM 私钥时必填。',
              420
            )}
          >
            <Input
              maxLength={320}
              autoComplete="off"
              aria-label="Service Account 邮箱"
              placeholder="bot@project.iam.gserviceaccount.com"
            />
          </Form.Item>
          <Form.Item
            preserve
            label="Token URI（可选）"
            name="service_account_token_uri"
            dependencies={['auth_type']}
            rules={[
              { max: 255, message: 'Token URI 不能超过 255 个字符' },
              {
                validator: async (_rule, value) => {
                  const uri = String(value ?? '').trim();
                  if (uri && !/^https?:\/\/\S+$/.test(uri)) {
                    throw new Error('Token URI 需以 http:// 或 https:// 开头');
                  }
                }
              }
            ]}
            tooltip={formHelp(
              '留空使用密钥 JSON 的 token_uri 或 https://oauth2.googleapis.com/token。',
              420
            )}
          >
            <Input
              maxLength={255}
              autoComplete="off"
              aria-label="Token URI"
              placeholder="https://oauth2.googleapis.com/token"
            />
          </Form.Item>
          <Form.Item
            preserve
            label="Scope（可选）"
            name="service_account_scope"
            dependencies={['auth_type']}
            rules={[
              { max: 1000, message: 'Scope 不能超过 1000 个字符' },
              {
                pattern: NO_CRLF_PATTERN,
                message: 'Scope 不能包含换行符'
              }
            ]}
            tooltip={formHelp(
              '留空默认 https://www.googleapis.com/auth/cloud-platform。',
              420
            )}
          >
            <Input
              maxLength={1000}
              autoComplete="off"
              aria-label="Scope"
              placeholder="https://www.googleapis.com/auth/cloud-platform"
            />
          </Form.Item>
        </>
      )}
      {renderExtraList('额外 Header', '额外 Header ')}
    </>
  );
}
