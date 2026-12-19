/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useRef } from 'react';
import {
  Table,
  Modal,
  Button,
  Input,
  InputNumber,
  Radio,
  Space,
  Typography,
  Popconfirm,
  message,
  Tag,
  Row,
  Col,
  Select,
  Switch,
} from 'antd';
import {
  ReloadOutlined,
  PlusOutlined,
  EditOutlined,
  CopyOutlined,
  DeleteOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { useThemeStore } from '../../../store/theme';
import {
  HA_DEFAULT_MELT,
  HA_MELT_CODES,
  haMeltLabel,
  haMeltSummary,
} from '../../../constants/relayStatusCodes';

const { Text } = Typography;

export type HaRuleDto = {
  id: string;
  name: string;
  retries: number;
  budget: number;
  ttfb?: number;
  queue_wait?: number;
  min_hop?: number;
  err: 'first' | 'last';
  melt: Record<string, number>;
  allow?: string[];
  deny?: string[];
  asset_domains?: string[];
  asset_domain_retry?: boolean;
  async_fail_retry?: boolean;
};

const HA_MAX_RETRIES = 100;
const HA_MAX_RULES = 32;

function newHaRuleId(): string {
  return `r${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

function newHaRule(): HaRuleDto {
  return {
    id: newHaRuleId(),
    name: '新规则',
    retries: 3,
    budget: 900,
    ttfb: 0,
    queue_wait: 0,
    min_hop: 5,
    err: 'first',
    melt: { ...HA_DEFAULT_MELT },
    allow: [],
    deny: [],
    asset_domains: [],
    asset_domain_retry: false,
    async_fail_retry: false,
  };
}

function cloneHaRule(r: HaRuleDto, overrides?: Partial<HaRuleDto>): HaRuleDto {
  return {
    ...r,
    ...overrides,
    melt: { ...(r.melt || {}) },
    allow: [...(r.allow || [])],
    deny: [...(r.deny || [])],
    asset_domains: [...(r.asset_domains || [])],
    asset_domain_retry: Boolean(r.asset_domain_retry),
    async_fail_retry: Boolean(r.async_fail_retry),
  };
}

export const HaConfigPanel: React.FC = () => {
  const isLight = useThemeStore((state) => state.themeMode === 'light');

  const [haRules, setHaRules] = useState<HaRuleDto[]>([]);
  const [haDef, setHaDef] = useState<string>('');
  const [haDraft, setHaDraft] = useState<HaRuleDto | null>(null);
  const [haDraftIsNew, setHaDraftIsNew] = useState(false);
  const [haCopySource, setHaCopySource] = useState<HaRuleDto | null>(null);
  const [haCopyName, setHaCopyName] = useState('');
  const [haKwImportTarget, setHaKwImportTarget] = useState<'allow' | 'deny' | 'both' | null>(null);
  const [haKwImportText, setHaKwImportText] = useState('');
  const [haKwImportMode, setHaKwImportMode] = useState<'append' | 'overwrite'>('append');
  const haKwFileInputRef = useRef<HTMLInputElement>(null);

  const [savingHa, setSavingHa] = useState(false);
  const [clearingHaRuntime, setClearingHaRuntime] = useState(false);

  const fetchHaConfigBase = async () => {
    try {
      const res = await (request.get('/plugins/high_availability_channel/ha-config') as Promise<any>);
      const rules: HaRuleDto[] = Array.isArray(res?.rules) && res.rules.length ? res.rules : [newHaRule()];
      const def = rules.some((r) => r.id === res?.def) ? res.def : rules[0].id;
      setHaRules(rules);
      setHaDef(def);
      setHaDraft(null);
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    fetchHaConfigBase();
  }, []);

  const openHaCreate = () => {
    if (haRules.length >= HA_MAX_RULES) {
      message.warning(`最多 ${HA_MAX_RULES} 条规则`);
      return;
    }
    setHaDraftIsNew(true);
    setHaDraft(newHaRule());
  };

  const openHaEdit = (r: HaRuleDto) => {
    setHaDraftIsNew(false);
    setHaDraft(cloneHaRule(r));
  };

  const openHaCopy = (r: HaRuleDto) => {
    if (haRules.length >= HA_MAX_RULES) {
      message.warning(`最多 ${HA_MAX_RULES} 条规则`);
      return;
    }
    setHaCopySource(r);
    setHaCopyName(`${r.name} 副本`);
  };

  const patchHaDraft = (fn: (r: HaRuleDto) => HaRuleDto) => {
    setHaDraft((d) => (d ? fn(d) : d));
  };

  const setHaDraftMelt = (key: string, secs: number) => {
    patchHaDraft((r) => {
      const melt = { ...r.melt };
      if (secs > 0) melt[key] = secs;
      else delete melt[key];
      return { ...r, melt };
    });
  };

  const setHaDraftAuthMelt = (secs: number) => {
    patchHaDraft((r) => {
      const melt = { ...r.melt };
      if (secs > 0) {
        melt['401'] = secs;
        melt['402'] = secs;
      } else {
        delete melt['401'];
        delete melt['402'];
      }
      return { ...r, melt };
    });
  };

  const normalizeHaKeywordList = (items: unknown[], base: string[] = [], mode: 'append' | 'overwrite' = 'append'): string[] => {
    const merged = mode === 'overwrite' ? [] : [...base];
    const seen = new Set(merged.map((s) => s.trim().toLowerCase()).filter(Boolean));
    const out = [...merged];
    for (const raw of items) {
      const s = String(raw ?? '').trim().replace(/^["']+|["'],?$/g, '').trim();
      if (!s || s.length > 128) continue;
      const lower = s.toLowerCase();
      if (!seen.has(lower)) {
        seen.add(lower);
        out.push(s);
        if (out.length >= 64) break;
      }
    }
    return out.slice(0, 64);
  };

  const parseHaKeywordsRaw = (rawText: string): { allow?: string[]; deny?: string[]; list?: string[] } => {
    const trimmed = rawText.trim();
    if (!trimmed) return {};
    try {
      const parsed = JSON.parse(trimmed);
      if (Array.isArray(parsed)) {
        return { list: parsed.map((x) => String(x ?? '')) };
      }
      if (parsed && typeof parsed === 'object') {
        const allow = Array.isArray((parsed as any).allow) ? (parsed as any).allow.map((x: unknown) => String(x ?? '')) : undefined;
        const deny = Array.isArray((parsed as any).deny) ? (parsed as any).deny.map((x: unknown) => String(x ?? '')) : undefined;
        if (allow || deny) return { allow, deny };
      }
    } catch {
      // 非 JSON 格式则按多行或分隔符解析
    }
    const hasNewline = /\r?\n/.test(trimmed);
    const parts = hasNewline ? trimmed.split(/\r?\n/) : trimmed.split(/[,;，；]+/);
    return { list: parts.map((s) => s.trim()).filter(Boolean) };
  };

  const openHaKeywordsImport = (target: 'allow' | 'deny' | 'both') => {
    setHaKwImportTarget(target);
    setHaKwImportText('');
    setHaKwImportMode('append');
  };

  const exportHaKeywords = (target: 'allow' | 'deny' | 'both') => {
    if (!haDraft) return;
    const payload = target === 'both'
      ? { allow: haDraft.allow || [], deny: haDraft.deny || [] }
      : (haDraft[target] || []);
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    const safeName = (haDraft.name || haDraft.id || 'ha-rule').replace(/[\\/:*?"<>|]/g, '_');
    const label = target === 'allow' ? '仅切渠不熔断' : target === 'deny' ? '直接报错不切渠' : '上游报错词';
    a.href = url;
    a.download = `${safeName}-${label}.json`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    message.success(`已导出${label}文件`);
  };

  const copyHaKeywords = (target: 'allow' | 'deny') => {
    if (!haDraft) return;
    const list = haDraft[target] || [];
    if (!list.length) {
      message.info('当前列表为空');
      return;
    }
    navigator.clipboard.writeText(list.join('\n')).then(() => {
      message.success(`已复制 ${list.length} 条关键词到剪贴板`);
    }).catch(() => {
      message.error('复制失败，请使用导出功能');
    });
  };

  const handleHaKwFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      setHaKwImportText(String(reader.result ?? ''));
    };
    reader.readAsText(file, 'utf-8');
  };

  const commitHaKeywordsImport = () => {
    if (!haDraft || !haKwImportTarget) return;
    const parsed = parseHaKeywordsRaw(haKwImportText);
    if (!parsed.list?.length && !parsed.allow && !parsed.deny) {
      message.warning('请输入或选择要导入的关键词内容');
      return;
    }
    if (parsed.allow || parsed.deny) {
      patchHaDraft((r) => ({
        ...r,
        allow: parsed.allow && (haKwImportTarget === 'both' || haKwImportTarget === 'allow')
          ? normalizeHaKeywordList(parsed.allow, r.allow || [], haKwImportMode)
          : r.allow,
        deny: parsed.deny && (haKwImportTarget === 'both' || haKwImportTarget === 'deny')
          ? normalizeHaKeywordList(parsed.deny, r.deny || [], haKwImportMode)
          : r.deny,
      }));
      message.success('上游报错词导入成功');
    } else if (parsed.list) {
      if (haKwImportTarget === 'both') {
        message.warning('批量导入时请提供包含 allow / deny 的 JSON，或在对应列表中单独导入');
        return;
      }
      const field = haKwImportTarget;
      const nextList = normalizeHaKeywordList(parsed.list, haDraft[field] || [], haKwImportMode);
      patchHaDraft((r) => ({ ...r, [field]: nextList }));
      message.success(`成功导入，当前共 ${nextList.length} 条关键词`);
    }
    setHaKwImportTarget(null);
    setHaKwImportText('');
  };

  const commitHaDraft = async () => {
    if (!haDraft) return;
    const nameTrim = (haDraft.name || '').trim();
    if (!nameTrim) {
      message.error('请填写规则名称');
      return;
    }
    const next: HaRuleDto = {
      ...haDraft,
      name: nameTrim,
      budget: haDraft.budget > 0 ? haDraft.budget : 900,
      ttfb: typeof haDraft.ttfb === 'number' && haDraft.ttfb >= 0 ? Math.min(500, haDraft.ttfb) : 0,
      queue_wait: typeof haDraft.queue_wait === 'number' && haDraft.queue_wait >= 0 ? haDraft.queue_wait : 0,
      min_hop: typeof haDraft.min_hop === 'number' && haDraft.min_hop >= 0 ? haDraft.min_hop : 0,
    };
    let nextRules: HaRuleDto[];
    if (haDraftIsNew) {
      if (haRules.some((r) => r.id === next.id)) {
        message.error('规则 id 冲突，请重试');
        return;
      }
      nextRules = [...haRules, next];
    } else {
      nextRules = haRules.map((r) => (r.id === next.id ? next : r));
    }

    try {
      setSavingHa(true);
      await request.post('/plugins/high_availability_channel/ha-config', { def: haDef, rules: nextRules });
      await request.post('/plugins/high_availability_channel/ha-runtime/clear');
      message.success(haDraftIsNew ? '新建高可用规则成功' : '编辑高可用规则成功');
      setHaRules(nextRules);
      setHaDraft(null);
      await fetchHaConfigBase();
    } catch (e: any) {
      console.error(e);
    } finally {
      setSavingHa(false);
    }
  };

  const commitHaCopy = async () => {
    if (!haCopySource || savingHa) return;
    if (haRules.length >= HA_MAX_RULES) {
      message.warning(`最多 ${HA_MAX_RULES} 条规则`);
      return;
    }
    const nameTrim = (haCopyName || '').trim();
    if (!nameTrim) {
      message.error('请填写规则名称');
      return;
    }
    const next = cloneHaRule(haCopySource, { id: newHaRuleId(), name: nameTrim });
    if (haRules.some((r) => r.id === next.id)) {
      message.error('规则 id 冲突，请重试');
      return;
    }
    const nextRules = [...haRules, next];
    try {
      setSavingHa(true);
      await request.post('/plugins/high_availability_channel/ha-config', { def: haDef, rules: nextRules });
      await request.post('/plugins/high_availability_channel/ha-runtime/clear');
      message.success('复制规则成功');
      setHaRules(nextRules);
      setHaCopySource(null);
      await fetchHaConfigBase();
    } catch (e: any) {
      console.error(e);
    } finally {
      setSavingHa(false);
    }
  };

  const setHaDefault = async (id: string) => {
    if (!haRules.some((r) => r.id === id)) return;
    try {
      setSavingHa(true);
      await request.post('/plugins/high_availability_channel/ha-config', { def: id, rules: haRules });
      await request.post('/plugins/high_availability_channel/ha-runtime/clear');
      setHaDef(id);
      message.success('已设为默认规则');
      await fetchHaConfigBase();
    } catch (e: any) {
      console.error(e);
    } finally {
      setSavingHa(false);
    }
  };

  const deleteHaRule = async (id: string) => {
    if (haRules.length <= 1) {
      message.warning('至少保留一条规则');
      return;
    }
    if (id === haDef) {
      message.warning('请先将其他规则设为默认后再删除');
      return;
    }
    const nextRules = haRules.filter((r) => r.id !== id);
    try {
      setSavingHa(true);
      await request.post('/plugins/high_availability_channel/ha-config', { def: haDef, rules: nextRules });
      await request.post('/plugins/high_availability_channel/ha-runtime/clear');
      setHaRules(nextRules);
      message.success('删除规则成功');
      await fetchHaConfigBase();
    } catch (e: any) {
      console.error(e);
    } finally {
      setSavingHa(false);
    }
  };

  const handleClearHaRuntime = async () => {
    try {
      setClearingHaRuntime(true);
      await request.post('/plugins/high_availability_channel/ha-runtime/clear');
      message.success('运行时缓存已清除');
    } catch (e: any) {
      console.error(e);
    } finally {
      setClearingHaRuntime(false);
    }
  };

  return (
    <div>
      <div
        style={{
          background: isLight ? '#fff' : '#141414',
          borderRadius: 8,
          border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: 14, flexWrap: 'wrap' }}>
          <Text strong style={{ color: isLight ? '#1f2937' : '#fff', fontSize: 14 }}>高可用规则模板</Text>
          <Space size={8} wrap>
            <Popconfirm
              title="清除本进程运行时缓存？"
              description="清空熔断表和规则缓存，下次调用从库加载。不改绑定与规则。"
              onConfirm={handleClearHaRuntime}
              okText="清除"
              cancelText="取消"
            >
              <Button icon={<ReloadOutlined />} loading={clearingHaRuntime}>
                清除运行时缓存
              </Button>
            </Popconfirm>
            <Button type="primary" icon={<PlusOutlined />} disabled={haRules.length >= HA_MAX_RULES} onClick={openHaCreate}>
              新建规则
            </Button>
          </Space>
        </div>
        <Table
          rowKey="id"
          size="middle"
          pagination={false}
          dataSource={haRules}
          scroll={{ x: 900 }}
          locale={{ emptyText: '暂无规则' }}
          columns={[
            {
              title: '规则名称',
              dataIndex: 'name',
              ellipsis: true,
              render: (name: string, r: HaRuleDto) => (
                <Space size={8}>
                  <Text strong>{name}</Text>
                  {r.id === haDef && <Tag color="blue">默认</Tag>}
                </Space>
              ),
            },
            {
              title: '最大尝试',
              dataIndex: 'retries',
              width: 90,
              align: 'center',
            },
            {
              title: '首包超时',
              dataIndex: 'ttfb',
              width: 90,
              align: 'center',
              render: (v?: number) => ((v && v > 0) ? `${v}s` : '关闭'),
            },
            {
              title: '满额排队',
              dataIndex: 'queue_wait',
              width: 90,
              align: 'center',
              render: (v?: number) => ((v && v > 0) ? `${v}s` : '不排队'),
            },
            {
              title: '切换余量',
              dataIndex: 'min_hop',
              width: 90,
              align: 'center',
              render: (v?: number) => `${v && v > 0 ? v : 5}s`,
            },
            {
              title: '墙钟预算',
              dataIndex: 'budget',
              width: 95,
              render: (v: number) => `${v > 0 ? v : 900}s`,
            },
            {
              title: '终态错误',
              dataIndex: 'err',
              width: 90,
              render: (v: string) => (v === 'last' ? '末败' : '首败'),
            },
            {
              title: '熔断摘要',
              key: 'melt',
              ellipsis: true,
              render: (_: unknown, r: HaRuleDto) => (
                <Text type="secondary" style={{ fontSize: 12 }}>{haMeltSummary(r.melt)}</Text>
              ),
            },
            {
              title: '名单',
              key: 'lists',
              width: 150,
              render: (_: unknown, r: HaRuleDto) => (
                <Text type="secondary" style={{ fontSize: 12 }}>
                  白{(r.allow || []).length} / 黑{(r.deny || []).length}
                  {(r.asset_domains || []).length > 0 ? ` / 域${(r.asset_domains || []).length}${r.asset_domain_retry ? '(重)' : ''}` : ''}
                  {r.async_fail_retry ? ' / 异步重提' : ''}
                </Text>
              ),
            },
            {
              title: '操作',
              key: 'actions',
              width: 268,
              fixed: 'right' as const,
              render: (_: unknown, r: HaRuleDto) => (
                <Space size={4} wrap>
                  <Button type="link" size="small" icon={<EditOutlined />} onClick={() => openHaEdit(r)}>编辑</Button>
                  <Button
                    type="link"
                    size="small"
                    icon={<CopyOutlined />}
                    disabled={haRules.length >= HA_MAX_RULES}
                    onClick={() => openHaCopy(r)}
                  >
                    复制
                  </Button>
                  <Button type="link" size="small" disabled={r.id === haDef} onClick={() => setHaDefault(r.id)}>设为默认</Button>
                  <Popconfirm
                    title="确认删除该规则？"
                    disabled={haRules.length <= 1 || r.id === haDef}
                    onConfirm={() => deleteHaRule(r.id)}
                  >
                    <Button
                      type="link"
                      size="small"
                      danger
                      icon={<DeleteOutlined />}
                      disabled={haRules.length <= 1 || r.id === haDef}
                    >
                      删除
                    </Button>
                  </Popconfirm>
                </Space>
              ),
            },
          ]}
        />
      </div>

      <Modal
        title={haDraftIsNew ? '新建高可用规则' : '编辑高可用规则'}
        open={!!haDraft}
        onCancel={() => setHaDraft(null)}
        onOk={commitHaDraft}
        confirmLoading={savingHa}
        okText="确定"
        cancelText="取消"
        width={720}
        destroyOnHidden
        styles={{ body: { maxHeight: '70vh', overflowY: 'auto', paddingTop: 12 } }}
      >
        {haDraft && (
          <>
            <Row gutter={16}>
              <Col span={24}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 6 }}>规则名称</Text>
                  <Input
                    value={haDraft.name}
                    maxLength={64}
                    onChange={(e) => patchHaDraft((r) => ({ ...r, name: e.target.value }))}
                  />
                </div>
              </Col>
            </Row>
            <Row gutter={16}>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>最大尝试次数（含首次）</Text>
                  <InputNumber
                    min={1}
                    max={HA_MAX_RETRIES}
                    style={{ width: '100%' }}
                    value={haDraft.retries}
                    onChange={(v) => patchHaDraft((r) => ({ ...r, retries: Number(v) || 1 }))}
                  />
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    含第一次调用；未达上限也可能因无可用子渠、熔断或命中「直接报错」词提前停
                  </Text>
                </div>
              </Col>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>终态错误</Text>
                  <div>
                    <Radio.Group
                      value={haDraft.err || 'first'}
                      onChange={(e) => patchHaDraft((r) => ({ ...r, err: e.target.value }))}
                    >
                      <Radio.Button value="first">首败</Radio.Button>
                      <Radio.Button value="last">末败</Radio.Button>
                    </Radio.Group>
                  </div>
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    首败对外展示首次失败原因；末败展示最后一次尝试的错误
                  </Text>
                </div>
              </Col>
            </Row>
            <Row gutter={16}>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>单次首包超时（秒，0=关闭）</Text>
                  <InputNumber
                    min={0}
                    max={500}
                    style={{ width: '100%' }}
                    value={haDraft.ttfb ?? 0}
                    onChange={(v) => patchHaDraft((r) => ({ ...r, ttfb: v === null ? 0 : Math.min(500, Math.max(0, Number(v))) }))}
                  />
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    向子渠道发出请求后才开始计时（不含排队耗时）。非流式请求需等完整生成完才返回首包，生图/思考建议设 240s+ 或 0 防误掐
                  </Text>
                </div>
              </Col>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>整次墙钟预算（秒）</Text>
                  <InputNumber
                    min={10}
                    max={3600}
                    style={{ width: '100%' }}
                    value={haDraft.budget > 0 ? haDraft.budget : 900}
                    onChange={(v) => patchHaDraft((r) => ({ ...r, budget: Math.max(10, Number(v) || 900) }))}
                  />
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    整次请求（含排队等待 + 多次切换重试）的总时间兜底底线（默认 900s），需避开外层反向代理 504
                  </Text>
                </div>
              </Col>
            </Row>
            <Row gutter={16}>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>满额排队等待（秒，0=不排队）</Text>
                  <InputNumber
                    min={0}
                    max={3600}
                    style={{ width: '100%' }}
                    value={haDraft.queue_wait ?? 0}
                    onChange={(v) => patchHaDraft((r) => ({ ...r, queue_wait: v === null ? 0 : Math.max(0, Number(v)) }))}
                  />
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    在发请求前排队等待 RPM 名额的上限，不占用首包超时计时；仅计入墙钟预算，超出直接返回 429
                  </Text>
                </div>
              </Col>
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>切换最少剩余时间（秒，0=默认5s）</Text>
                  <InputNumber
                    min={0}
                    max={3600}
                    style={{ width: '100%' }}
                    value={haDraft.min_hop ?? 0}
                    onChange={(v) => patchHaDraft((r) => ({ ...r, min_hop: v === null ? 0 : Math.max(0, Number(v)) }))}
                  />
                  <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                    切换下一个备用渠道前，墙钟预算至少需剩下的秒数；不足则停止切换，防时间不够白等超时
                  </Text>
                </div>
              </Col>
            </Row>
            <Text strong style={{ display: 'block', marginBottom: 8 }}>熔断冷却（秒，0=关闭）</Text>
            <Row gutter={16}>
              {HA_MELT_CODES.filter((c) => c !== '401' && c !== '402').map((code) => (
                <Col span={12} key={code}>
                  <div style={{ marginBottom: 16 }}>
                    <Text type="secondary" style={{ fontSize: 12 }}>{haMeltLabel(code)}</Text>
                    <InputNumber
                      min={0}
                      style={{ width: '100%' }}
                      value={haDraft.melt?.[code] || 0}
                      onChange={(v) => setHaDraftMelt(code, Number(v) || 0)}
                    />
                  </div>
                </Col>
              ))}
              <Col span={12}>
                <div style={{ marginBottom: 16 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>401·402 鉴权失效/欠费</Text>
                  <InputNumber
                    min={0}
                    style={{ width: '100%' }}
                    value={haDraft.melt?.['401'] || haDraft.melt?.['402'] || 0}
                    onChange={(v) => setHaDraftAuthMelt(Number(v) || 0)}
                  />
                </div>
              </Col>
            </Row>
            <div style={{ marginTop: 8 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  仅切渠·不熔断（上游报错词）{(haDraft.allow?.length || 0) > 0 ? ` (${haDraft.allow?.length})` : ''}
                </Text>
                <Space size={4}>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} onClick={() => openHaKeywordsImport('allow')}>导入</Button>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.allow?.length} onClick={() => exportHaKeywords('allow')}>导出</Button>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.allow?.length} onClick={() => copyHaKeywords('allow')}>复制</Button>
                  <Button type="link" size="small" danger style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.allow?.length} onClick={() => patchHaDraft((r) => ({ ...r, allow: [] }))}>清空</Button>
                </Space>
              </div>
              <Select
                mode="tags"
                style={{ width: '100%' }}
                placeholder="回车添加，或点击右上角批量导入"
                tokenSeparators={['\n']}
                open={false}
                suffixIcon={null}
                value={haDraft.allow || []}
                onChange={(v: string[]) => patchHaDraft((r) => ({ ...r, allow: v }))}
              />
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4, marginBottom: 14 }}>
                仅匹配上游报错；命中仍切备渠，但不熔断当前渠道（如临时限流、偶发抖动）
              </Text>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  直接报错·不切渠（上游报错词）{(haDraft.deny?.length || 0) > 0 ? ` (${haDraft.deny?.length})` : ''}
                </Text>
                <Space size={4}>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} onClick={() => openHaKeywordsImport('deny')}>导入</Button>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.deny?.length} onClick={() => exportHaKeywords('deny')}>导出</Button>
                  <Button type="link" size="small" style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.deny?.length} onClick={() => copyHaKeywords('deny')}>复制</Button>
                  <Button type="link" size="small" danger style={{ padding: '0 4px', height: 20, fontSize: 12 }} disabled={!haDraft.deny?.length} onClick={() => patchHaDraft((r) => ({ ...r, deny: [] }))}>清空</Button>
                </Space>
              </div>
              <Select
                mode="tags"
                style={{ width: '100%' }}
                placeholder="回车添加，或点击右上角批量导入"
                tokenSeparators={['\n']}
                open={false}
                suffixIcon={null}
                value={haDraft.deny || []}
                onChange={(v: string[]) => patchHaDraft((r) => ({ ...r, deny: v }))}
              />
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                仅匹配上游报错；命中直接报错、不切备渠也不熔断，优先于上方规则（如内容审核、参数非法）
              </Text>
              <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 6, marginBottom: 14 }}>
                <Space size={8}>
                  <Button type="link" size="small" style={{ padding: 0, height: 20, fontSize: 12 }} onClick={() => openHaKeywordsImport('both')}>批量导入报错词(JSON)</Button>
                  <Button type="link" size="small" style={{ padding: 0, height: 20, fontSize: 12 }} disabled={!haDraft.allow?.length && !haDraft.deny?.length} onClick={() => exportHaKeywords('both')}>一键导出报错词(JSON)</Button>
                </Space>
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  产物域名白名单（图片/视频）{(haDraft.asset_domains?.length || 0) > 0 ? ` (${haDraft.asset_domains?.length})` : ''}
                </Text>
                <Space size={10}>
                  <Space size={4}>
                    <Text type="secondary" style={{ fontSize: 12 }}>违规重生成</Text>
                    <Switch
                      size="small"
                      disabled={!haDraft.asset_domains?.length}
                      checked={Boolean(haDraft.asset_domain_retry)}
                      onChange={(checked) => patchHaDraft((r) => ({ ...r, asset_domain_retry: checked }))}
                    />
                  </Space>
                  <Button
                    type="link"
                    size="small"
                    danger
                    style={{ padding: '0 4px', height: 20, fontSize: 12 }}
                    disabled={!haDraft.asset_domains?.length}
                    onClick={() => patchHaDraft((r) => ({ ...r, asset_domains: [], asset_domain_retry: false }))}
                  >
                    清空
                  </Button>
                </Space>
              </div>
              <Select
                mode="tags"
                style={{ width: '100%' }}
                placeholder="cdn.example.com 或 *.example.com，留空不校验"
                tokenSeparators={['\n', ',', '，']}
                open={false}
                suffixIcon={null}
                value={haDraft.asset_domains || []}
                onChange={(v: string[]) =>
                  patchHaDraft((r) => ({
                    ...r,
                    asset_domains: v,
                    asset_domain_retry: v.length > 0 && Boolean(r.asset_domain_retry),
                  }))
                }
              />
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4, marginBottom: 14 }}>
                {haDraft.asset_domain_retry
                  ? '仅校验 http(s) URL；违规自动关上游并切其他子渠重生成（无备渠则失败退款，绝不返回违规地址）'
                  : '仅校验 http(s) URL；违规自动关上游，本次直接返回（开启「违规重生成」则切其他子渠重生成）'}
              </Text>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>异步失败自动切渠重提</Text>
                <Switch
                  size="small"
                  checked={Boolean(haDraft.async_fail_retry)}
                  onChange={(checked) => patchHaDraft((r) => ({ ...r, async_fail_retry: checked }))}
                />
              </div>
              <Text type="secondary" style={{ fontSize: 11, display: 'block' }}>
                图片/视频轮询遇 429/5xx/401/402 或白名单词切渠重提（复用原任务号；400/风控直接退款）
              </Text>
            </div>
          </>
        )}
      </Modal>

      <Modal
        title={
          haKwImportTarget === 'allow'
            ? '导入「仅切渠·不熔断」报错词'
            : haKwImportTarget === 'deny'
              ? '导入「直接报错·不切渠」报错词'
              : '批量导入上游报错词'
        }
        open={!!haKwImportTarget}
        onCancel={() => setHaKwImportTarget(null)}
        onOk={commitHaKeywordsImport}
        okText="确定导入"
        cancelText="取消"
        width={560}
        destroyOnHidden
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
          <Radio.Group
            size="small"
            value={haKwImportMode}
            onChange={(e) => setHaKwImportMode(e.target.value)}
          >
            <Radio.Button value="append">追加合并（自动去重）</Radio.Button>
            <Radio.Button value="overwrite">覆盖现有列表</Radio.Button>
          </Radio.Group>
          <div>
            <input
              ref={haKwFileInputRef}
              type="file"
              accept=".json,.txt,application/json,text/plain"
              style={{ display: 'none' }}
              onChange={handleHaKwFileChange}
            />
            <Button size="small" onClick={() => haKwFileInputRef.current?.click()}>
              选择文件 (.json / .txt)
            </Button>
          </div>
        </div>
        <Input.TextArea
          rows={8}
          value={haKwImportText}
          onChange={(e) => setHaKwImportText(e.target.value)}
          placeholder={
            haKwImportTarget === 'both'
              ? '请粘贴或上传导出的 JSON 对象，例如：\n{\n  "allow": ["keyword1"],\n  "deny": ["safety system", "Unknown parameter"]\n}'
              : '支持直接粘贴或选择文件导入：\n1. 每行一条报错关键词（支持含空格短语，如 safety system）\n2. JSON 数组格式：["safety system", "Unknown parameter"]\n3. 导出的 JSON 对象：{"allow": [...], "deny": [...]}'
          }
        />
        <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 6 }}>
          单条关键词最长 128 字符，单个列表最多保留 64 条，导入时自动忽略大小写去重。
        </Text>
      </Modal>

      <Modal
        title="复制高可用规则"
        open={!!haCopySource}
        onCancel={() => setHaCopySource(null)}
        onOk={commitHaCopy}
        confirmLoading={savingHa}
        okText="确定"
        cancelText="取消"
        destroyOnHidden
      >
        <div style={{ marginBottom: 8 }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            将复制「{haCopySource?.name}」的全部参数，仅名称不同
          </Text>
        </div>
        <Input
          autoFocus
          maxLength={64}
          placeholder="请输入新规则名称"
          value={haCopyName}
          onChange={(e) => setHaCopyName(e.target.value)}
          onPressEnter={commitHaCopy}
        />
      </Modal>
    </div>
  );
};

export default HaConfigPanel;
