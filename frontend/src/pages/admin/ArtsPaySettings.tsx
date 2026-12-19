import type { ReactNode } from 'react';
import { Alert, Form, Input, Select } from 'antd';

export default function ArtsPaySettings({ callbackBlock, hasCredentials }: {
  callbackBlock: ReactNode;
  hasCredentials: boolean;
}) {
  const secretPlaceholder = hasCredentials ? '留空沿用该商户已有密钥' : undefined;
  return (
    <>
      <Alert type="info" showIcon style={{ borderRadius: 8 }}
        title="ArtsAPI 支付接入指引"
        description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
          <div>1. 在「ArtsAPI支付平台」获取商户的 AppID 和 AppSecret。</div>
          <div>2. 为该商户添加下方 Webhook 回调地址，将获取的 WebhookSecret 填入表单后保存。</div>
        </div>}
      />
      {callbackBlock}
      <Form.Item label="默认收款渠道" name="channel" rules={[{ required: true }]} extra="钱包展示商户已获授权的全部渠道，并优先选中此项。">
        <Select options={[{ value: 'antom', label: 'Antom' }, { value: 'stripe', label: 'Stripe 信用卡' }, { value: 'hyperbc', label: 'HyperBC' }, { value: 'infini', label: 'Infini' }]} />
      </Form.Item>
      <Form.Item label="ArtsAPI 上游地址" name="base_url" rules={[{ required: true, whitespace: true, message: '请输入 ArtsAPI 上游地址' }]}>
        <Input placeholder="https://pay.example.com" />
      </Form.Item>
      <Form.Item label="AppID" name="app_id" rules={[{ required: true, whitespace: true, message: '请输入 AppID' }]}>
        <Input placeholder="输入 ArtsAPI 分配的 AppID" />
      </Form.Item>
      <Form.Item label="AppSecret" name="secret" rules={[{ required: !hasCredentials, message: '请输入 AppSecret' }]}>
        <Input.Password autoComplete="new-password" placeholder={secretPlaceholder || '输入商户的 AppSecret'} />
      </Form.Item>
      <Form.Item label="WebhookSecret" name="webhook_secret" rules={[{ required: !hasCredentials, message: '请输入 WebhookSecret' }]}>
        <Input.Password autoComplete="new-password" placeholder={secretPlaceholder || '输入回调端点的 WebhookSecret'} />
      </Form.Item>
    </>
  );
}
