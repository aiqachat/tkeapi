/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  App,
  Button,
  Grid,
  Input,
  Modal,
  Segmented,
  Select,
  Space,
  Spin,
  Switch,
  Tag,
  Typography,
} from 'antd';
import { CopyOutlined } from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { parseRemoteModelBilling } from './billingPricing';
import type { LocalClassificationsBundle, RemoteModelItem } from './PublishModelModal';
import {
  extractApiError,
  formatRate,
  type ActiveMirrorInfo,
  type ShadcnUiTokens,
} from './shared';

const { Text } = Typography;

type CopyMode = 'full' | 'model_only' | 'billing_only';

interface LocalBillingRuleOption {
  id: number;
  pid: string;
  name: string;
  billing_type: string;
  billing_rule: string;
}

interface LocalForwardRuleOption {
  id: number;
  eid: string;
  name: string;
  rule_type: string;
  category: string;
}

interface LocalOptionsResponse {
  billing_rules?: LocalBillingRuleOption[];
  forward_rules?: LocalForwardRuleOption[];
  classifications?: LocalClassificationsBundle;
}

interface CopyToLocalResponse {
  ok: boolean;
  mode: CopyMode;
  model_id?: number | null;
  mid?: string | null;
  local_name?: string | null;
  local_model_id?: string | null;
  billing_rule_id?: number | null;
  billing_rule_created?: boolean;
  billing_rule_pid?: string | null;
  billing_rule_name?: string | null;
  is_active?: boolean;
  warnings?: string[];
}

interface CopySourceSummary {
  id: number;
  name: string;
  remote_currency: string;
  remote_currency_symbol: string;
  site_currency: string;
  site_currency_symbol: string;
  currency_same: boolean;
  effective_currency_rate: number;
  currency_unresolved: boolean;
}

interface CopyToLocalModalProps {
  open: boolean;
  source: CopySourceSummary | null;
  model: RemoteModelItem | null;
  activeMirror: ActiveMirrorInfo | null;
  isLight: boolean;
  ui: ShadcnUiTokens;
  onClose: () => void;
}

function matchClassIdByName(
  options: Array<{ id: number; name: string; name_en?: string }>,
  upstreamName?: string,
): number | undefined {
  const target = (upstreamName || '').trim().toLowerCase();
  if (!target) return undefined;
  const hit = options.find(
    (o) =>
      o.name.trim().toLowerCase() === target ||
      (o.name_en || '').trim().toLowerCase() === target,
  );
  return hit?.id;
}

function matchForwardRuleIds(
  remoteRules: RemoteModelItem['forward_rules'],
  localRules: LocalForwardRuleOption[],
): number[] {
  if (!remoteRules || remoteRules.length === 0) return [];
  const candidates = localRules.filter((r) => (r.rule_type || '').trim().toLowerCase() !== 'tkeapi');
  const ids: number[] = [];
  const seen = new Set<number>();
  for (const item of remoteRules) {
    const rEid = (item.eid || '').trim().toLowerCase();
    const rName = (item.name || '').trim();
    const hit =
      (rEid
        ? candidates.find((c) => (c.eid || '').trim().toLowerCase() === rEid)
        : undefined) ||
      (rName ? candidates.find((c) => (c.name || '').trim() === rName) : undefined);
    if (hit && !seen.has(hit.id)) {
      seen.add(hit.id);
      ids.push(hit.id);
    }
  }
  return ids;
}

function isSourceManagedPid(pid: string): boolean {
  return /^[A-Z0-9]{2}-/i.test((pid || '').trim());
}

const CopyToLocalModal: React.FC<CopyToLocalModalProps> = ({
  open,
  source,
  model,
  activeMirror,
  isLight,
  ui,
  onClose,
}) => {
  const { message } = App.useApp();
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs);

  const [loadingOptions, setLoadingOptions] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [billingRules, setBillingRules] = useState<LocalBillingRuleOption[]>([]);
  const [forwardRules, setForwardRules] = useState<LocalForwardRuleOption[]>([]);
  const [classifications, setClassifications] = useState<LocalClassificationsBundle>({
    providers: [],
    api_providers: [],
    types: [],
  });

  const [mode, setMode] = useState<CopyMode>('full');
  const [localName, setLocalName] = useState('');
  const [localModelId, setLocalModelId] = useState('');
  const [billingRuleName, setBillingRuleName] = useState('');
  const [providerId, setProviderId] = useState<number | null | undefined>(undefined);
  const [apiProviderId, setApiProviderId] = useState<number | null | undefined>(undefined);
  const [typeId, setTypeId] = useState<number | null | undefined>(undefined);
  const [selectedBillingRuleId, setSelectedBillingRuleId] = useState<number | undefined>(undefined);
  const [selectedForwardRuleIds, setSelectedForwardRuleIds] = useState<number[]>([]);
  const [isActive, setIsActive] = useState(false);

  const reqSeqRef = useRef(0);
  const initializedKeyRef = useRef<string | null>(null);

  const hasValidBilling = Boolean(
    model && !model.billing_invalid && model.billing && typeof model.billing === 'object',
  );
  const mirrorBlocksModels = Boolean(activeMirror);
  const canFull = hasValidBilling && !mirrorBlocksModels;
  const canModelOnly = !mirrorBlocksModels;
  const canBillingOnly = hasValidBilling;
  const isCurrencyUnresolved = Boolean(source?.currency_unresolved);
  const fxScale =
    source && !source.currency_same && source.effective_currency_rate > 0
      ? source.effective_currency_rate
      : 1;
  const displaySymbol = source
    ? source.currency_same
      ? source.remote_currency_symbol || source.site_currency_symbol
      : source.site_currency_symbol || source.remote_currency_symbol
    : '';

  const parsedBilling = useMemo(
    () =>
      model ? parseRemoteModelBilling(model.billing, model.discounts, model.category) : null,
    [model],
  );

  useEffect(() => {
    if (!open || !model || !source) {
      initializedKeyRef.current = null;
      return;
    }
    const initKey = `${source.id}:${model.mid || model.model_id}`;
    if (initializedKeyRef.current === initKey) return;
    initializedKeyRef.current = initKey;
    const defaultMode: CopyMode = canFull
      ? 'full'
      : canBillingOnly
        ? 'billing_only'
        : 'model_only';
    setMode(defaultMode);
    setLocalName(model.display_name || model.model_id || '');
    setLocalModelId(model.model_id || '');
    setBillingRuleName(model.billing?.name || model.display_name || model.model_id || '');
    setProviderId(undefined);
    setApiProviderId(undefined);
    setTypeId(undefined);
    setSelectedBillingRuleId(undefined);
    setSelectedForwardRuleIds([]);
    setIsActive(false);

    const seq = ++reqSeqRef.current;
    setLoadingOptions(true);
    void (async () => {
      try {
        const res = (await request.get(
          '/plugins/tkeapi_model_source/local-options',
        )) as LocalOptionsResponse;
        if (reqSeqRef.current !== seq) return;
        const brs = res?.billing_rules ?? [];
        const frs = res?.forward_rules ?? [];
        const cls: LocalClassificationsBundle = {
          providers: res?.classifications?.providers ?? [],
          api_providers: res?.classifications?.api_providers ?? [],
          types: res?.classifications?.types ?? [],
        };
        setBillingRules(brs);
        setForwardRules(frs);
        setClassifications(cls);

        setProviderId(matchClassIdByName(cls.providers, model.provider));
        setApiProviderId(matchClassIdByName(cls.api_providers, model.api_provider));
        setTypeId(matchClassIdByName(cls.types, model.category));
        setSelectedForwardRuleIds(matchForwardRuleIds(model.forward_rules, frs));

        if (source.currency_same && model.billing?.name) {
          const targetName = model.billing.name.trim();
          const ownedMatch = brs.find(
            (r) => r.name.trim() === targetName && !isSourceManagedPid(r.pid),
          );
          const anyMatch = ownedMatch || brs.find((r) => r.name.trim() === targetName);
          if (anyMatch) {
            setSelectedBillingRuleId(anyMatch.id);
          }
        }
      } catch (err) {
        if (reqSeqRef.current !== seq) return;
        message.error(extractApiError(err, '加载本站分类与规则选项失败'));
      } finally {
        if (reqSeqRef.current === seq) {
          setLoadingOptions(false);
        }
      }
    })();
  }, [open, model, source, canFull, canBillingOnly, message]);

  const needModel = mode !== 'billing_only';
  const needNewBilling = mode !== 'model_only';
  const modeDisabled =
    (mode === 'full' && !canFull) ||
    (mode === 'model_only' && !canModelOnly) ||
    (mode === 'billing_only' && !canBillingOnly);

  const handleSubmit = async () => {
    if (!source || !model?.mid || modeDisabled || isCurrencyUnresolved) return;
    const trimmedName = localName.trim();
    const trimmedModelId = localModelId.trim();
    if (needModel && (!trimmedName || !trimmedModelId)) {
      message.warning('请填写模型展示名称与对外 model_id');
      return;
    }
    if (mode === 'model_only' && !selectedBillingRuleId) {
      message.warning('只复制模型时请选择要绑定的本站已有计费规则');
      return;
    }

    const payload: Record<string, unknown> = {
      remote_mid: model.mid,
      mode,
    };
    if (providerId !== undefined) payload.provider_id = providerId;
    if (typeId !== undefined) payload.type_id = typeId;
    if (needModel) {
      payload.local_name = trimmedName;
      payload.local_model_id = trimmedModelId;
      if (apiProviderId !== undefined) payload.api_provider_id = apiProviderId;
      payload.forward_rule_ids = selectedForwardRuleIds;
      payload.is_active = isActive;
    }
    if (mode === 'model_only') {
      payload.billing_rule_id = selectedBillingRuleId;
    }
    if (needNewBilling && billingRuleName.trim()) {
      payload.billing_rule_name = billingRuleName.trim();
    }

    setSubmitting(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${source.id}/copy-to-local`,
        payload,
      )) as CopyToLocalResponse;
      if (mode === 'full') {
        message.success(
          `已完整复制：模型 MID ${res.mid || '--'} + 计费规则「${res.billing_rule_name || '--'}」[${res.billing_rule_pid || '--'}]`,
        );
      } else if (mode === 'model_only') {
        message.success(`已复制模型到站点运营模型（MID ${res.mid || '--'}）`);
      } else {
        message.success(
          `已复制计费规则：「${res.billing_rule_name || '--'}」[${res.billing_rule_pid || '--'}]`,
        );
      }
      if (Array.isArray(res.warnings) && res.warnings.length > 0) {
        for (const w of res.warnings) {
          message.warning(w);
        }
      }
      onClose();
    } catch (err) {
      message.error(extractApiError(err, '复制失败，请检查配置后重试'));
    } finally {
      setSubmitting(false);
    }
  };

  const fieldLabelStyle: React.CSSProperties = {
    fontSize: 12,
    color: ui.textSecondary,
    marginBottom: 4,
    display: 'block',
  };

  const billingSelectOptions = useMemo(
    () =>
      billingRules.map((r) => ({
        value: r.id,
        label: `[${r.pid || r.id}] ${r.name}${r.billing_type ? ` · ${r.billing_type}` : ''}`,
      })),
    [billingRules],
  );

  const forwardSelectOptions = useMemo(
    () =>
      forwardRules.map((r) => ({
        value: r.id,
        label: `${r.name}${r.eid ? ` (${r.eid})` : ''}${r.rule_type === 'tkeapi' ? ' · 源直通' : ''}`,
      })),
    [forwardRules],
  );

  const renderClassSelect = (
    label: string,
    value: number | null | undefined,
    onChange: (next: number | null | undefined) => void,
    options: Array<{ id: number; name: string }>,
    upstreamName?: string,
  ) => (
    <div>
      <span style={fieldLabelStyle}>{label}</span>
      <Select
        style={{ width: '100%' }}
        allowClear
        showSearch
        optionFilterProp="label"
        value={value === null ? undefined : value}
        placeholder={
          upstreamName && value === undefined
            ? `留空自动创建「${upstreamName}」`
            : '未设置'
        }
        onChange={(next) => onChange(next === undefined ? null : next)}
        options={options.map((o) => ({ value: o.id, label: o.name }))}
      />
    </div>
  );

  const cleanFxText = Number.isFinite(fxScale) ? Number(fxScale.toFixed(6)).toString() : '1';

  return (
    <Modal
      open={open}
      title={
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, paddingRight: 24 }}>
          <CopyOutlined style={{ color: ui.textSecondary }} />
          <span style={{ fontWeight: 600 }}>
            {model
              ? `复制到站点运营模型 · ${model.display_name || model.model_id}`
              : '复制到站点运营模型'}
          </span>
        </div>
      }
      width={isMobile ? 'calc(100vw - 24px)' : 640}
      style={isMobile ? { top: 20 } : undefined}
      destroyOnHidden
      mask={{ closable: !submitting }}
      onCancel={() => {
        if (!submitting) onClose();
      }}
      footer={
        <Space size={8}>
          <Button disabled={submitting} onClick={onClose}>
            取消
          </Button>
          <Button
            type="primary"
            icon={<CopyOutlined />}
            loading={submitting}
            disabled={loadingOptions || modeDisabled || isCurrencyUnresolved || !model?.mid}
            onClick={() => void handleSubmit()}
          >
            {mode === 'full'
              ? '确认完整复制'
              : mode === 'model_only'
                ? '确认复制模型'
                : '确认复制计费规则'}
          </Button>
        </Space>
      }
    >
      <Spin spinning={loadingOptions}>
        <Space vertical size={14} style={{ width: '100%', marginTop: 8 }}>
          {activeMirror ? (
            <Alert
              type="warning"
              showIcon
              title={`当前站点已开启「源站镜像」（${activeMirror.source_name}）`}
              description="镜像模式下禁止新建站点运营模型，仅支持「只复制计费规则」为独立 6xxxx 规则。"
            />
          ) : null}

          {source && !source.currency_same ? (
            isCurrencyUnresolved ? (
              <Alert
                type="error"
                showIcon
                title="跨币种汇率未就绪，已阻止复制"
                description={`上游币种（${source.remote_currency}）与本站币种（${source.site_currency}）不同，且尚未获取实时汇率或设置手动汇率。请先刷新模型源汇率或改为手动汇率后再复制。`}
              />
            ) : (
              <Alert
                type="info"
                showIcon
                title={`跨币种自动折算：1 ${source.remote_currency} ≈ ${cleanFxText} ${source.site_currency}`}
                description="复制的计费单价与预扣基准将自动按上述汇率折算为本站币种，时段配置自动转换至本站时区。"
              />
            )
          ) : null}

          <div>
            <span style={fieldLabelStyle}>复制内容</span>
            <Segmented<CopyMode>
              block
              value={mode}
              onChange={(val) => setMode(val)}
              options={[
                { label: '完整复制模型', value: 'full', disabled: !canFull },
                { label: '只复制模型', value: 'model_only', disabled: !canModelOnly },
                { label: '只复制计费规则', value: 'billing_only', disabled: !canBillingOnly },
              ]}
            />
            <div style={{ marginTop: 6, fontSize: 12, color: ui.textMuted }}>
              {mode === 'full'
                ? '新建独立站点运营模型（300xxx MID）与独立计费规则（6xxxx PID），不绑定模型源，不受同步/解绑影响。'
                : mode === 'model_only'
                  ? '仅新建独立站点运营模型（不新建计费规则），需绑定一条本站已启用的计费规则。'
                  : '仅按上游原价新建一条独立计费规则（6xxxx PID），不创建或修改任何模型。'}
            </div>
          </div>

          {needModel ? (
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr',
                gap: 12,
              }}
            >
              <div>
                <span style={fieldLabelStyle}>展示名称</span>
                <Input
                  value={localName}
                  onChange={(e) => setLocalName(e.target.value)}
                  placeholder="请输入站点模型展示名称"
                />
              </div>
              <div>
                <span style={fieldLabelStyle}>对外 model_id</span>
                <Input
                  value={localModelId}
                  onChange={(e) => setLocalModelId(e.target.value)}
                  placeholder="请输入对外调用 model_id"
                />
              </div>
            </div>
          ) : null}

          {needNewBilling ? (
            <div>
              <span style={fieldLabelStyle}>新计费规则名称</span>
              <Input
                value={billingRuleName}
                onChange={(e) => setBillingRuleName(e.target.value)}
                placeholder="默认使用上游计费规则名；重名时自动追加 PID 后缀"
              />
            </div>
          ) : null}

          {mode === 'model_only' ? (
            <div>
              <span style={fieldLabelStyle}>绑定本站已有计费规则（必填）</span>
              <Select
                style={{ width: '100%' }}
                showSearch
                allowClear
                optionFilterProp="label"
                value={selectedBillingRuleId}
                onChange={(v) => setSelectedBillingRuleId(v)}
                placeholder="请选择本站已启用的计费规则"
                options={billingSelectOptions}
              />
            </div>
          ) : null}

          <div
            style={{
              display: 'grid',
              gridTemplateColumns: isMobile
                ? '1fr'
                : needModel
                  ? 'repeat(3, 1fr)'
                  : 'repeat(2, 1fr)',
              gap: 12,
            }}
          >
            {renderClassSelect(
              '官方品牌',
              providerId,
              setProviderId,
              classifications.providers,
              model?.provider,
            )}
            {needModel
              ? renderClassSelect(
                  'API 服务商',
                  apiProviderId,
                  setApiProviderId,
                  classifications.api_providers,
                  model?.api_provider,
                )
              : null}
            {renderClassSelect(
              '模型类型',
              typeId,
              setTypeId,
              classifications.types,
              model?.category,
            )}
          </div>

          {needModel ? (
            <>
              <div>
                <span style={fieldLabelStyle}>转发规则（自动跳过源直通规则，可按需调整）</span>
                <Select
                  mode="multiple"
                  style={{ width: '100%' }}
                  allowClear
                  showSearch
                  optionFilterProp="label"
                  value={selectedForwardRuleIds}
                  onChange={(vals) => setSelectedForwardRuleIds(vals)}
                  placeholder="可选：留空则复制后在模型管理中配置"
                  options={forwardSelectOptions}
                />
              </div>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 12,
                  padding: '10px 12px',
                  borderRadius: 8,
                  border: `1px solid ${ui.border}`,
                  background: isLight ? '#fafafa' : 'rgba(255,255,255,0.03)',
                }}
              >
                <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                  <Text strong style={{ fontSize: 12.5, color: ui.text }}>
                    复制后立即启用
                  </Text>
                  <Text style={{ fontSize: 11.5, color: ui.textMuted }}>
                    默认停用（原折扣不随复制带入，统一按 1.0 原价初始化），建议配置渠道与售价后再开启。
                  </Text>
                </div>
                <Switch checked={isActive} onChange={setIsActive} />
              </div>
            </>
          ) : null}

          {needNewBilling && parsedBilling ? (
            <div
              style={{
                padding: '10px 12px',
                borderRadius: 8,
                border: `1px solid ${ui.border}`,
                background: isLight ? '#fafafa' : 'rgba(255,255,255,0.03)',
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  marginBottom: parsedBilling.entries.length > 0 ? 6 : 0,
                }}
              >
                <Text style={{ fontSize: 12, color: ui.textSecondary }}>
                  将复制的上游原价计费明细
                </Text>
                <Tag style={{ margin: 0, fontSize: 11 }}>{parsedBilling.ruleLabel}</Tag>
              </div>
              {parsedBilling.entries.length > 0 ? (
                <div
                  style={{
                    display: 'flex',
                    flexWrap: 'wrap',
                    gap: '4px 14px',
                    fontSize: 12,
                    fontVariantNumeric: 'tabular-nums',
                    color: ui.text,
                  }}
                >
                  {parsedBilling.entries.slice(0, 8).map((entry, idx) => (
                    <span key={`${entry.label}-${idx}`}>
                      <span style={{ color: ui.textMuted }}>{entry.label}：</span>
                      {formatRate(entry.rawPrice * fxScale, displaySymbol)}
                      <span style={{ color: ui.textMuted }}>{entry.unit}</span>
                    </span>
                  ))}
                  {parsedBilling.entries.length > 8 ? (
                    <span style={{ color: ui.textMuted }}>
                      等共 {parsedBilling.entries.length} 项（保存时完整复制）
                    </span>
                  ) : null}
                </div>
              ) : (
                <Text style={{ fontSize: 12, color: ui.textMuted }}>
                  保存时将完整复制计费规则配置（含阶梯与扩展字段）。
                </Text>
              )}
            </div>
          ) : null}
        </Space>
      </Spin>
    </Modal>
  );
};

export default CopyToLocalModal;
