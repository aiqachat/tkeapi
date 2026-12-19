import { Button, Col, Divider, Input, Row, Space, Switch, Typography } from 'antd';
import { ArrowDownOutlined, ArrowUpOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons';

interface FooterLink { label: string; path?: string; href?: string; enabled?: boolean }

export interface PortalFooterSettings {
  brand_name: string;
  description: string;
  links_title: string;
  links: FooterLink[];
  news_title: string;
  news_description: string;
  company_name: string;
  company_address: string;
  icp_number: string;
  copyright: string;
  terms_enabled: boolean;
  terms_text: string;
  terms_link: string;
  privacy_enabled: boolean;
  privacy_text: string;
  privacy_link: string;
}

type TextKey = Exclude<keyof PortalFooterSettings, 'links' | 'terms_enabled' | 'privacy_enabled'>;

export default function PortalFooterFields({ value, onChange, modelPortal = false }: {
  value?: Partial<PortalFooterSettings>;
  onChange?: (next: Partial<PortalFooterSettings>) => void;
  modelPortal?: boolean;
}) {
  const config = value || {};
  const links = config.links ?? [];
  const pathKey = modelPortal ? 'href' : 'path';
  const change = (patch: Partial<PortalFooterSettings>) => onChange?.({ ...config, ...patch });
  const changeLink = (index: number, patch: Partial<FooterLink>) =>
    change({ links: links.map((link, i) => i === index ? { ...link, ...patch } : link) });
  function moveLink(from: number, to: number) {
    const next = [...links];
    next.splice(to, 0, ...next.splice(from, 1));
    change({ links: next });
  }
  function field(key: TextKey, label: string, multiline = false) {
    const props = { value: config[key] ?? '', 'aria-label': label, onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => change({ [key]: e.target.value }) };
    return <label className="block"><span className="block mb-1">{label}</span>
      {multiline ? <Input.TextArea {...props} rows={3} /> : <Input {...props} />}
    </label>;
  }
  return <Space vertical size="middle" className="w-full">
    <Typography.Text strong>品牌与简介</Typography.Text>
    {field('brand_name', '底部品牌名称（支持 中文|English）')}
    {field('description', '品牌简介（支持 中文|English）', true)}
    <Divider className="!my-0" />
    <Typography.Text strong>产品与服务</Typography.Text>
    {field('links_title', '产品与服务栏目标题（支持 中文|English）')}
    {links.map((link, i) => <Row gutter={[8, 4]} align="middle" key={i}>
      <Col><Switch size="small" aria-label="展示底部链接" checked={link.enabled !== false} onChange={enabled => changeLink(i, { enabled })} /></Col>
      <Col xs={18} sm={7}><Input aria-label="底部链接名称" placeholder="链接名称，如 文档|Docs" value={link.label} onChange={e => changeLink(i, { label: e.target.value })} /></Col>
      <Col xs={16} sm={8}><Input aria-label="底部链接地址" placeholder="站内路径或 https:// 地址" value={link[pathKey] ?? ''} onChange={e => changeLink(i, { [pathKey]: e.target.value })} /></Col>
      <Col><Space size={0}>
        <Button type="text" aria-label="上移链接" icon={<ArrowUpOutlined />} disabled={i === 0} onClick={() => moveLink(i, i - 1)} />
        <Button type="text" aria-label="下移链接" icon={<ArrowDownOutlined />} disabled={i === links.length - 1} onClick={() => moveLink(i, i + 1)} />
        <Button type="text" danger aria-label="移除链接" icon={<DeleteOutlined />} onClick={() => change({ links: links.filter((_, index) => index !== i) })} />
      </Space></Col>
    </Row>)}
    <Button icon={<PlusOutlined />} onClick={() => change({ links: [...links, { label: '新链接|New Link', [pathKey]: modelPortal ? '/' : '/home', enabled: true }] })}>添加底部链接</Button>
    <Divider className="!my-0" />
    <Typography.Text strong>开发者资讯</Typography.Text>
    {field('news_title', '资讯栏目标题（支持 中文|English）')}
    {field('news_description', '栏目说明（支持 中文|English）', true)}
    <Divider className="!my-0" />
    <Typography.Text strong>公司与法律信息</Typography.Text>
    {field('copyright', '版权信息')}
    {field('company_name', '公司名称')}
    {field('company_address', '公司地址')}
    {field('icp_number', '备案号（可选）')}
    {(['terms', 'privacy'] as const).map(key => {
      const title = key === 'terms' ? '服务条款' : '隐私政策';
      const enabled = config[`${key}_enabled`] !== false;
      return <div key={key}><Space className="mb-2">
        <Switch size="small" aria-label={'显示' + title} checked={enabled} onChange={v => change({ [`${key}_enabled`]: v })} />{title}
      </Space><Row gutter={[8, 4]}>
        <Col xs={24} sm={12}><Input aria-label={title + '名称'} disabled={!enabled} value={config[`${key}_text`] ?? ''} placeholder={title} onChange={e => change({ [`${key}_text`]: e.target.value })} /></Col>
        <Col xs={24} sm={12}><Input aria-label={title + '链接'} disabled={!enabled} value={config[`${key}_link`] ?? ''} placeholder={'/legal/' + key} onChange={e => change({ [`${key}_link`]: e.target.value })} /></Col>
      </Row></div>;
    })}
  </Space>;
}
