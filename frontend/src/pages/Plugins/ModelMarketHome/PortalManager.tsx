import { useEffect, useState } from 'react';
import { Alert, App, AutoComplete, Button, Card, Col, Form, Grid, Input, Modal, Radio, Row, Space, Spin, Switch, Tabs, Upload } from 'antd';
import { ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, HomeOutlined, LayoutOutlined, MenuOutlined, MessageOutlined, PlusOutlined, SettingOutlined, UploadOutlined } from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import PortalFooterFields from '../shared/PortalFooterFields';
import useSettingsStore from '../../../store/settings';
import { portalConfig, type PortalConfig, type PortalContact, type SavedPortalConfig } from './portalConfig';
import MarketContacts from './MarketContacts';

const base = '/plugins/model_market_home';
type Section = keyof PortalConfig;
const panels = [
  { key: 'home', label: '首页配置', icon: <HomeOutlined aria-hidden /> },
  { key: 'navigation', label: '导航管理', icon: <MenuOutlined aria-hidden /> },
  { key: 'footer', label: '底部管理', icon: <LayoutOutlined aria-hidden /> },
  { key: 'contacts', label: '商务咨询', icon: <MessageOutlined aria-hidden /> },
  { key: 'appearance', label: '其他配置', icon: <SettingOutlined aria-hidden /> },
] as const;

function ImageField({ value = '', onChange, uploading, onUploadChange, disabled }: {
  value?: string; onChange?: (value: string) => void; uploading: boolean; onUploadChange: (busy: boolean) => void; disabled: boolean;
}) {
  const { message } = App.useApp();
  return <Space vertical className="w-full">
    <Input aria-label="图片地址" value={value} onChange={e => onChange?.(e.target.value)} allowClear disabled={disabled || uploading}
      placeholder="填写图片地址，或上传到门户存储" />
    <Upload accept="image/png,image/jpeg,image/webp,image/gif" showUploadList={false} disabled={disabled || uploading}
      beforeUpload={async file => {
        if (file.size > 5 * 1024 * 1024) { message.error('图片大小不能超过 5 MB'); return false; }
        onUploadChange(true);
        try {
          const data = await request.post<unknown, { file_url: string }>(base + '/images', file, { headers: { 'Content-Type': 'application/octet-stream' } });
          onChange?.(data.file_url);
        } catch { /* 请求拦截器展示上传错误。 */ }
        finally { onUploadChange(false); }
        return false;
      }}>
      <Button disabled={disabled} loading={uploading} icon={<UploadOutlined />}>上传图片</Button>
    </Upload>
    {value && <img src={value} alt="当前图片预览" style={{ height: 52, maxWidth: '100%', objectFit: 'contain' }} />}
  </Space>;
}

function LinkFields() {
  return <Form.List name="links">{(fields, { add, remove, move }) => <Space vertical className="w-full">
    {fields.map(({ key, name }, i) => <Row gutter={[8, 4]} align="top" key={key}>
      <Col xs={24} sm={7}><Form.Item name={[name, 'label']} rules={[{ required: true, whitespace: true, message: '请填写名称' }]} style={{ margin: 0 }}>
        <Input aria-label="链接名称" placeholder="如 行情榜单|Market rankings" />
      </Form.Item></Col>
      <Col xs={24} sm={10}><Form.Item name={[name, 'href']} rules={[{ required: true, message: '请填写跳转地址' }]} style={{ margin: 0 }}>
        <Input aria-label="跳转地址" placeholder="站内路径、页内锚点或 https:// 地址" />
      </Form.Item></Col>
      <Col><Space size={0}>
        <Button type="text" aria-label="上移链接" icon={<ArrowUpOutlined />} disabled={i === 0} onClick={() => move(i, i - 1)} />
        <Button type="text" aria-label="下移链接" icon={<ArrowDownOutlined />} disabled={i === fields.length - 1} onClick={() => move(i, i + 1)} />
        <Button type="text" danger aria-label="移除链接" icon={<DeleteOutlined />} onClick={() => remove(name)} />
      </Space></Col>
    </Row>)}
    <Button icon={<PlusOutlined />} onClick={() => add({ label: '', href: '' })}>添加链接</Button>
  </Space>}</Form.List>;
}

const channelSuggestions = ['企业微信', '微信', 'Telegram', '邮箱', '飞书', 'WhatsApp'].map(value => ({ value }));

function ContactFields() {
  return <Form.List name="items">{(fields, { add, remove }) => <Space vertical className="mb-4 w-full">
    <p>每行是一种公开联系方式。渠道可重复，也可输入自定义名称。显示名称和渠道支持「中文|English」。</p>
    {fields.map(({ key, name }) => <Row gutter={[12, 4]} align="top" key={key}>
      <Col xs={24} sm={6}><Form.Item label="显示名称" name={[name, 'label']} rules={[{ required: true, whitespace: true, message: '请填写显示名称' }]}>
        <Input placeholder="如 企业采购" />
      </Form.Item></Col>
      <Col xs={24} sm={6}><Form.Item label="渠道" name={[name, 'channel']} rules={[{ required: true, whitespace: true, message: '请填写渠道' }]}>
        <AutoComplete options={channelSuggestions} placeholder="选择或输入渠道" />
      </Form.Item></Col>
      <Col xs={20} sm={10}><Form.Item label="账号、邮箱或链接" name={[name, 'value']} rules={[{ required: true, whitespace: true, message: '请填写联系方式' }]}>
        <Input placeholder="微信号、邮箱或 https:// 链接" />
      </Form.Item></Col>
      <Col xs={4} sm={2}><Button className="mt-7" type="text" danger aria-label="删除联系方式" icon={<DeleteOutlined />} onClick={() => remove(name)} /></Col>
    </Row>)}
    <Button icon={<PlusOutlined />} onClick={() => add({ label: '', channel: '', value: '' })}>添加联系方式</Button>
  </Space>}</Form.List>;
}

function SectionForm({ section, initial }: { section: Section; initial: PortalConfig[Section] }) {
  const [saving, setSaving] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [preview, setPreview] = useState<PortalContact[] | null>(null);
  const { message } = App.useApp();
  return <Form layout="vertical" initialValues={section === 'footer' ? { footer: initial } : initial} disabled={saving} onFinish={async values => {
    if (uploading) return;
    setSaving(true);
    try {
      // 页脚保存接口要求 contacts 布尔值，保存时同时关闭旧配置中的开关。
      await request.put(base + '/portal-config', { [section]: section === 'footer' ? { ...values.footer, contacts: false } : values });
      if (section === 'contacts') setPreview(values.items);
      message.success('门户设置已保存');
    } catch { /* 请求拦截器展示保存错误，保留表单内容。 */ }
    finally { setSaving(false); }
  }}>
    {section === 'home' && <>
      <Form.Item name="title" label="首页标题" extra="门户文案支持双语，可按「中文|English」填写。" rules={[{ required: true, whitespace: true, message: '请填写首页标题' }]}><Input /></Form.Item>
      <Form.Item name="subtitle" label="首页简介"><Input.TextArea rows={2} placeholder="留空时显示当前行情摘要" /></Form.Item>
      <Form.Item name="cover" label="首屏封面"><ImageField disabled={saving} uploading={uploading} onUploadChange={setUploading} /></Form.Item>
    </>}
    {section === 'navigation' && <>
      <Form.Item name="brand" label="门户品牌名称"><Input placeholder="默认使用站点名称" /></Form.Item>
      <Form.Item name="logo" label="品牌 Logo"><ImageField disabled={saving} uploading={uploading} onUploadChange={setUploading} /></Form.Item>
      <Form.Item name="search" label="显示模型广场搜索" valuePropName="checked"><Switch /></Form.Item>
      <Form.Item name="links_align" label="桌面导航链接对齐方式">
        <Radio.Group optionType="button" options={[{ label: '左对齐', value: 'left' }, { label: '居中', value: 'center' }, { label: '右对齐', value: 'right' }]} />
      </Form.Item>
      <Form.Item label="导航链接"><LinkFields /></Form.Item>
    </>}
    {section === 'footer' && <Form.Item name="footer"><PortalFooterFields modelPortal /></Form.Item>}
    {section === 'contacts' && <ContactFields />}
    {section === 'appearance' && <>
      <Form.Item name="page_title" label="浏览器标题"><Input placeholder="默认使用首页标题和品牌名称" /></Form.Item>
      <Form.Item name="palette" label="门户配色"><Radio.Group optionType="button" options={[{ label: '经典靛蓝', value: 'indigo' }, { label: '松林绿', value: 'forest' }]} /></Form.Item>
    </>}
    <Button type="primary" htmlType="submit" disabled={uploading} loading={saving}>{section === 'contacts' ? '保存并预览' : '保存设置'}</Button>
    {preview !== null && <Modal title="商务咨询" open onCancel={() => setPreview(null)} footer={null}>
      {preview.length ? <MarketContacts items={preview} /> : <p>联系方式已清空，门户将隐藏商务咨询和「联系我们」入口。</p>}
    </Modal>}
  </Form>;
}

export default function PortalManager() {
  const { md } = Grid.useBreakpoint();
  const [config, setConfig] = useState<PortalConfig>();
  const [error, setError] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    request.get<unknown, SavedPortalConfig>(base + '/portal-config', { signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setConfig(portalConfig(data, useSettingsStore.getState().settings)); })
      .catch(() => { if (!controller.signal.aborted) setError(true); });
    return () => controller.abort();
  }, [attempt]);
  if (error) return <Alert type="error" showIcon title="门户设置加载失败" action={<Button onClick={() => { setError(false); setAttempt(n => n + 1); }}>重试</Button>} />;
  if (!config) return <Spin />;
  return <Tabs tabPlacement={md ? 'start' : 'top'} items={panels.map(({ key, label, icon }) => ({
    key, label, icon, children: <Card title={label}><SectionForm section={key} initial={config[key]} /></Card>,
  }))} />;
}
