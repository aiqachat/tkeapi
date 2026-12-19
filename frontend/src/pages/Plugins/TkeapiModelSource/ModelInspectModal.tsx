/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Button, Descriptions, Grid, Modal, Space, Tag, Typography } from 'antd';
import { CopyOutlined, SyncOutlined } from '@ant-design/icons';
import {
  parseDiscountScheduleSlots,
  parseRemoteModelBilling,
  resolveUpstreamDiscountProfile,
} from './billingPricing';
import type { RemoteModelItem } from './PublishModelModal';
import {
  formatDiscount,
  formatRate,
  renderDiscountSchedulePopover,
  renderPriceEntriesPopover,
  type PriceCurrencyFormatOptions,
} from './shared';

const { Text } = Typography;

interface ModelInspectModalProps {
  model: RemoteModelItem | null;
  activeSymbol: string;
  currencyScale?: number;
  isConvertedCurrency?: boolean;
  fxNote?: string;
  currencyToggle?: React.ReactNode;
  isLight: boolean;
  refreshing?: boolean;
  onRefresh?: (model: RemoteModelItem) => void;
  onClose: () => void;
  onCopy: (text: string, label: string) => void;
}

const ModelInspectModal: React.FC<ModelInspectModalProps> = ({
  model: inspectModel,
  activeSymbol,
  currencyScale = 1,
  isConvertedCurrency = false,
  fxNote,
  currencyToggle,
  isLight,
  refreshing = false,
  onRefresh,
  onClose,
  onCopy,
}) => {
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs);
  const descCol = isMobile ? 1 : 2;
  const scale = Number.isFinite(currencyScale) && currencyScale > 0 ? currencyScale : 1;
  const converted = Boolean(isConvertedCurrency);
  const priceOptions: PriceCurrencyFormatOptions = converted
    ? { scale, converted: true, fxNote }
    : { scale: 1, converted: false };
  const fmtRate = (v: number | null | undefined) =>
    v === null || v === undefined || !Number.isFinite(v) ? '--' : formatRate(v * scale, activeSymbol);
  return (
      <Modal
        open={Boolean(inspectModel)}
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap', paddingRight: 28 }}>
            <span>
              {inspectModel
                ? `模型详情 · ${inspectModel.display_name || inspectModel.model_id}`
                : '模型详情'}
            </span>
            {currencyToggle}
          </div>
        }
        onCancel={() => onClose()}
        width={isMobile ? 'calc(100vw - 24px)' : 760}
        style={isMobile ? { top: 16 } : undefined}
        destroyOnHidden
        footer={
          <Space wrap>
            {inspectModel && onRefresh ? (
              <Button
                icon={<SyncOutlined spin={refreshing} />}
                loading={refreshing}
                onClick={() => onRefresh(inspectModel)}
              >
                刷新数据
              </Button>
            ) : null}
            {inspectModel ? (
              <Button
                icon={<CopyOutlined />}
                onClick={() =>
                  onCopy(JSON.stringify(inspectModel, null, 2), '完整 JSON')
                }
              >
                复制 JSON
              </Button>
            ) : null}
            <Button type="primary" onClick={() => onClose()}>
              关闭
            </Button>
          </Space>
        }
      >
        {inspectModel ? (() => {
          const d = inspectModel.discounts;
          const b = inspectModel.billing;
          const parsed = parseRemoteModelBilling(b, d, inspectModel.category);
          const upstreamProfile = resolveUpstreamDiscountProfile(d);
          const slots = parseDiscountScheduleSlots(
            d?.effective_discount_schedule || d?.discount_schedule,
          );
          return (
            <Space vertical size={14} style={{ width: '100%', marginTop: 8 }}>
              <Descriptions size="small" bordered column={descCol}>
                <Descriptions.Item label="唯一 MID">
                  <Text code>{inspectModel.mid || '--'}</Text>
                </Descriptions.Item>
                <Descriptions.Item label="模型 ID">
                  <Text code>{inspectModel.model_id || '--'}</Text>
                </Descriptions.Item>
                <Descriptions.Item label="原始 ID">
                  <Text code>{inspectModel.original_id || '--'}</Text>
                </Descriptions.Item>
                <Descriptions.Item label="展示名称">
                  {inspectModel.display_name || '--'}
                </Descriptions.Item>
                <Descriptions.Item label="品牌 / 分类">
                  {inspectModel.provider || '--'} / {inspectModel.category || '--'}
                  {inspectModel.api_provider ? ` (${inspectModel.api_provider})` : ''}
                </Descriptions.Item>
                <Descriptions.Item label="计费状态">
                  {inspectModel.billing_invalid ? (
                    <Tag color="error">计费无效</Tag>
                  ) : (
                    <Tag color="success">正常</Tag>
                  )}
                </Descriptions.Item>
                <Descriptions.Item label="计费规则">
                  {b
                    ? `${parsed.ruleLabel}${b.name ? ` · ${b.name}` : ''}${b.pid ? ` [${b.pid}]` : ''}`
                    : '--'}
                </Descriptions.Item>
                <Descriptions.Item label="预扣基准">
                  {inspectModel.pre_deduction != null
                    ? converted
                      ? `${fmtRate(inspectModel.pre_deduction)}（源站 ${inspectModel.pre_deduction}）`
                      : inspectModel.pre_deduction
                    : '--'}
                </Descriptions.Item>
                <Descriptions.Item label="上游转发协议">
                  {inspectModel.forward_rules && inspectModel.forward_rules.length > 0 ? (
                    <Space size={4} wrap>
                      {inspectModel.forward_rules.map((fr, idx) => (
                        <Tag key={idx} style={{ margin: 0, fontSize: 11 }}>
                          {fr.name || fr.eid || '--'}
                        </Tag>
                      ))}
                    </Space>
                  ) : (
                    '--'
                  )}
                </Descriptions.Item>
              </Descriptions>

              {d ? (
                <Descriptions size="small" bordered column={descCol} title="折扣信息">
                  <Descriptions.Item label="全站折扣开关">
                    {d.global_discount_enabled === 1 ? '开启' : '关闭'}
                  </Descriptions.Item>
                  <Descriptions.Item label="当前全站折扣">
                    {formatDiscount(d.global_discount)}
                  </Descriptions.Item>
                  <Descriptions.Item label="基准全站折扣">
                    {d.base_global_discount != null ? formatDiscount(d.base_global_discount) : '--'}
                  </Descriptions.Item>
                  {d.cache_read_global_discount != null || d.cache_read_effective_discount != null ? (
                    <Descriptions.Item label="缓存读取全站 / 生效折扣">
                      {d.cache_read_global_discount != null ? formatDiscount(d.cache_read_global_discount) : '--'} /{' '}
                      {d.cache_read_effective_discount != null ? formatDiscount(d.cache_read_effective_discount) : '--'}
                    </Descriptions.Item>
                  ) : null}
                  <Descriptions.Item label="账户等级折扣">
                    {formatDiscount(d.user_level_discount)}
                  </Descriptions.Item>
                  <Descriptions.Item label="单模型专属折扣">
                    {d.user_model_discount != null
                      ? `${formatDiscount(d.user_model_discount)}${d.user_model_discount_limited ? '（受底价保护）' : ''}${d.user_model_cache_read_discount != null ? ` · 读缓 ${formatDiscount(d.user_model_cache_read_discount)}` : ''}`
                      : d.user_model_cache_read_discount != null
                        ? `读缓 ${formatDiscount(d.user_model_cache_read_discount)}`
                        : '--'}
                  </Descriptions.Item>
                  <Descriptions.Item label="专属折扣截止">
                    {d.user_model_discount_end_at || '--'}
                  </Descriptions.Item>
                  {upstreamProfile.scheduleKind === 'limited' ? (
                    <Descriptions.Item label="限时活动折扣">
                      {upstreamProfile.limitedDiscount !== null
                        ? formatDiscount(upstreamProfile.limitedDiscount)
                        : upstreamProfile.limitedResolutions.length > 0
                          ? `分辨率 ${upstreamProfile.limitedResolutions.length} 项`
                          : '已开启'}
                      {upstreamProfile.endAt ? ` · 至 ${upstreamProfile.endAt}` : ''}
                    </Descriptions.Item>
                  ) : null}
                  {d.regular_effective_discount != null || d.peak_effective_discount != null ? (
                    <Descriptions.Item label="常规 / 峰值成本倍率">
                      {formatDiscount(d.regular_effective_discount)} /{' '}
                      {formatDiscount(d.peak_effective_discount)}
                    </Descriptions.Item>
                  ) : null}
                  {d.site_timezone ? (
                    <Descriptions.Item label="上游运营时区">
                      {d.site_timezone}
                    </Descriptions.Item>
                  ) : null}
                  <Descriptions.Item label="当前生效折扣" span={descCol}>
                    <Tag color="gold" style={{ fontWeight: 600 }}>
                      {formatDiscount(d.effective_discount)}
                    </Tag>
                  </Descriptions.Item>
                  {d.resolution_discounts && Object.keys(d.resolution_discounts).length > 0 ? (
                    <Descriptions.Item label="全站分辨率折扣" span={descCol}>
                      <Space size={4} wrap>
                        {Object.entries(d.resolution_discounts).map(([k, v]) => (
                          <Tag key={k} color="cyan">
                            {k.toUpperCase()}: {formatDiscount(v)}
                          </Tag>
                        ))}
                      </Space>
                    </Descriptions.Item>
                  ) : null}
                  {d.user_model_resolution_discounts &&
                  Object.keys(d.user_model_resolution_discounts).length > 0 ? (
                    <Descriptions.Item label="专属分辨率折扣" span={descCol}>
                      <Space size={4} wrap>
                        {Object.entries(d.user_model_resolution_discounts).map(([k, v]) => (
                          <Tag key={k} color="green">
                            {k.toUpperCase()}: {formatDiscount(v)}
                          </Tag>
                        ))}
                      </Space>
                    </Descriptions.Item>
                  ) : null}
                  {slots.length > 0 ? (
                    <Descriptions.Item label="时段折扣计划" span={descCol}>
                      {renderDiscountSchedulePopover(slots, isLight)}
                    </Descriptions.Item>
                  ) : null}
                </Descriptions>
              ) : null}

              {b ? (
                <Descriptions
                  size="small"
                  bordered
                  column={descCol}
                  title={converted && fxNote ? `基础计费单价（已按 ${fxNote} 折算）` : '基础计费单价'}
                >
                  <Descriptions.Item label="输入单价">
                    {fmtRate(b.prompt_rate)}
                  </Descriptions.Item>
                  <Descriptions.Item label="输出单价">
                    {fmtRate(b.completion_rate)}
                  </Descriptions.Item>
                  <Descriptions.Item label="缓存单价">
                    {fmtRate(b.cached_rate)}
                  </Descriptions.Item>
                  <Descriptions.Item label={parsed.parsedExtended?.request_unit === 'per_1k' ? '按千次单价' : '按次 / 按张单价'}>
                    {fmtRate(b.fixed_rate)}
                  </Descriptions.Item>
                  <Descriptions.Item label={parsed.parsedExtended?.duration_unit === 'minute' ? '按分钟单价' : '按秒单价'}>
                    {fmtRate(b.duration_rate)}
                  </Descriptions.Item>
                  <Descriptions.Item label="Claude 写 / 读缓存">
                    {fmtRate(b.claude_cache_creation_rate)} /{' '}
                    {fmtRate(b.claude_cache_read_rate)}
                  </Descriptions.Item>
                </Descriptions>
              ) : null}

              {parsed.entries.length > 0 ? (
                <div>
                  <Text strong style={{ display: 'block', marginBottom: 6, fontSize: 13 }}>
                    价格明细（共 {parsed.entries.length} 项）
                  </Text>
                  {renderPriceEntriesPopover(parsed.entries, activeSymbol, isLight, priceOptions)}
                </div>
              ) : null}

              <details>
                <summary style={{ cursor: 'pointer', fontSize: 12, opacity: 0.75 }}>
                  查看原始数据 (JSON)
                </summary>
                <pre
                  style={{
                    margin: '8px 0 0',
                    maxHeight: 280,
                    overflow: 'auto',
                    fontSize: 11.5,
                    padding: 10,
                    borderRadius: 6,
                    background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.05)',
                  }}
                >
                  {JSON.stringify(inspectModel, null, 2)}
                </pre>
              </details>
            </Space>
          );
        })() : null}
      </Modal>

  );
};

export default ModelInspectModal;
