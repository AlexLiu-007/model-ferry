import { Form, Input, Modal, Select } from 'antd';
import {
  BILLING_ITEM_CATEGORY_OPTIONS,
  BILLING_ITEM_UNIT_OPTIONS,
  type BillingItemCategory,
  type BillingItemStatus,
  type BillingItemSummary,
  type BillingItemUnit
} from '../../api/billingItems';
import { STATUS_OPTIONS } from '../models/constants';

export interface BillingItemFormValues {
  code: string;
  name: string;
  unit: BillingItemUnit;
  category: BillingItemCategory;
  description?: string;
  status?: BillingItemStatus;
}

interface BillingItemFormModalProps {
  open: boolean;
  record: BillingItemSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: BillingItemFormValues) => Promise<void>;
}

export function BillingItemFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: BillingItemFormModalProps) {
  const [form] = Form.useForm<BillingItemFormValues>();
  const isEdit = record !== null;

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑计量项' : '新建计量项'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-billing-item'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          code: record?.code ?? '',
          name: record?.name ?? '',
          unit: record?.unit ?? 'token',
          category: record?.category ?? 'input',
          description: record?.description ?? '',
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="计量项编码"
          name="code"
          rules={[
            { required: true, message: '请输入计量项编码' },
            {
              pattern: /^[a-z][a-z0-9_]{1,63}$/,
              message: '编码需为小写 snake_case（字母开头，2-64 位）'
            }
          ]}
        >
          <Input
            maxLength={64}
            disabled={isEdit}
            autoComplete="off"
            aria-label="计量项编码"
            placeholder="如 text_input"
          />
        </Form.Item>
        <Form.Item
          label="名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入计量项名称' },
            { max: 100, message: '名称不能超过 100 个字符' }
          ]}
        >
          <Input
            maxLength={100}
            autoComplete="off"
            aria-label="计量项名称"
            placeholder="如 文本输入"
          />
        </Form.Item>
        <Form.Item
          label="单位"
          name="unit"
          rules={[{ required: true, message: '请选择单位' }]}
        >
          <Select
            options={BILLING_ITEM_UNIT_OPTIONS}
            aria-label="计量项单位"
          />
        </Form.Item>
        <Form.Item
          label="分类"
          name="category"
          rules={[{ required: true, message: '请选择分类' }]}
        >
          <Select
            options={BILLING_ITEM_CATEGORY_OPTIONS}
            aria-label="计量项分类"
          />
        </Form.Item>
        <Form.Item label="描述" name="description">
          <Input.TextArea
            maxLength={500}
            rows={3}
            aria-label="计量项描述"
          />
        </Form.Item>
        {isEdit && (
          <Form.Item label="状态" name="status">
            <Select options={STATUS_OPTIONS} aria-label="计量项状态" />
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}
