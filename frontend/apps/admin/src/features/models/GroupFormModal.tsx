import { Form, Input, InputNumber, Modal, Select } from 'antd';
import type { GroupStatus, GroupSummary } from '../../api/groups';
import {
  MULTIPLIER_MAX,
  MULTIPLIER_MIN,
  STATUS_OPTIONS
} from './constants';

export interface GroupFormValues {
  name: string;
  multiplier: number;
  description?: string;
  status: GroupStatus;
}

interface GroupFormModalProps {
  open: boolean;
  record: GroupSummary | null;
  submitting: boolean;
  onCancel: () => void;
  onSubmit: (values: GroupFormValues) => Promise<void>;
}

export function GroupFormModal({
  open,
  record,
  submitting,
  onCancel,
  onSubmit
}: GroupFormModalProps) {
  const [form] = Form.useForm<GroupFormValues>();
  const isEdit = record !== null;

  return (
    <Modal
      open={open}
      title={isEdit ? '编辑分组' : '新建分组'}
      okText={isEdit ? '保存修改' : '创建'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={onCancel}
      destroyOnHidden
    >
      <Form
        key={record?.id ?? 'create-group'}
        form={form}
        layout="vertical"
        preserve={false}
        requiredMark={false}
        initialValues={{
          name: record?.name ?? '',
          multiplier: record ? record.multiplier_bp / 10000 : 1.0,
          description: record?.description ?? '',
          status: record?.status ?? 'active'
        }}
        onFinish={(values) => {
          void onSubmit(values);
        }}
      >
        <Form.Item
          label="分组名称"
          name="name"
          rules={[
            { required: true, whitespace: true, message: '请输入分组名称' },
            { max: 64, message: '分组名称不能超过 64 个字符' }
          ]}
        >
          <Input
            maxLength={64}
            autoComplete="off"
            aria-label="分组名称"
            placeholder="如 default、vip"
          />
        </Form.Item>
        <Form.Item
          label="倍率"
          name="multiplier"
          extra="范围 0.0001~10.0（如 0.8 表示 8 折/0.8 倍，最多 4 位小数）"
          rules={[
            { required: true, message: '请输入倍率' },
            {
              type: 'number',
              min: MULTIPLIER_MIN,
              max: MULTIPLIER_MAX,
              message: '倍率需在 0.0001 到 10.0 之间'
            },
            {
              validator: (_, value: number | undefined) => {
                if (value === undefined || value === null) {
                  return Promise.resolve();
                }
                if (
                  Math.abs(value * 10000 - Math.round(value * 10000)) >=
                  1e-6
                ) {
                  return Promise.reject(new Error('倍率最多 4 位小数'));
                }
                return Promise.resolve();
              }
            }
          ]}
        >
          <InputNumber
            step={0.0001}
            precision={4}
            style={{ width: '100%' }}
            aria-label="分组倍率"
            placeholder="0.0001-10.0"
          />
        </Form.Item>
        <Form.Item
          label="描述"
          name="description"
          rules={[{ max: 500, message: '描述不能超过 500 个字符' }]}
        >
          <Input.TextArea maxLength={500} rows={3} aria-label="分组描述" />
        </Form.Item>
        <Form.Item label="状态" name="status" rules={[{ required: true }]}>
          <Select options={STATUS_OPTIONS} aria-label="分组状态" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
