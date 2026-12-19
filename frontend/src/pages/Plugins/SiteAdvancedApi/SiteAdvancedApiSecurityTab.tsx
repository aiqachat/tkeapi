/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  App,
  Button,
  Divider,
  Form,
  InputNumber,
  Space,
  Spin,
  Switch,
  Tag,
  Typography,
} from 'antd';
import {
  DeleteOutlined,
  PlusOutlined,
  ReloadOutlined,
  SafetyCertificateOutlined,
  SaveOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import useSettingsStore from '../../../store/settings';
import { useThemeStore } from '../../../store/theme';

const { Text } = Typography;

interface ConcurrencyTierItem {
  max_available: number | null;
  max_inflight: number;
}

interface SecurityConfigPayload {
  concurrency_limit: {
    enabled: boolean;
    tiers: ConcurrencyTierItem[];
  };
}

interface RawConcurrencyTier {
  max_available?: number | string | null;
  max_inflight?: number | string | null;
}

interface RawSecurityConfigResponse {
  concurrency_limit?: {
    enabled?: boolean;
    tiers?: RawConcurrencyTier[];
  };
}

const DEFAULT_CONCURRENCY_TIERS: ConcurrencyTierItem[] = [
  { max_available: 20, max_inflight: 1 },
  { max_available: 50, max_inflight: 3 },
];

function normalizeSecurityConfig(raw?: RawSecurityConfigResponse | null): SecurityConfigPayload {
  const limit = raw?.concurrency_limit;
  const tiers: ConcurrencyTierItem[] =
    Array.isArray(limit?.tiers) && limit.tiers.length > 0
      ? limit.tiers.map((t) => ({
          max_available:
            t?.max_available === undefined || t?.max_available === null || t?.max_available === ''
              ? null
              : Number(t.max_available),
          max_inflight:
            typeof t?.max_inflight === 'number' ? Math.max(0, Math.floor(t.max_inflight)) : 1,
        }))
      : DEFAULT_CONCURRENCY_TIERS.map((t) => ({ ...t }));
  return {
    concurrency_limit: {
      enabled: limit?.enabled === true,
      tiers,
    },
  };
}

function dumpSecurityConfig(values?: RawSecurityConfigResponse | null): SecurityConfigPayload {
  const limit = values?.concurrency_limit || {};
  const rawTiers = Array.isArray(limit.tiers) ? limit.tiers : [];
  const tiers: ConcurrencyTierItem[] = (
    rawTiers.length > 0 ? rawTiers : DEFAULT_CONCURRENCY_TIERS
  ).map((t) => ({
    max_available:
      t?.max_available === undefined || t?.max_available === null || t?.max_available === ''
        ? null
        : Math.max(0, Number(t.max_available)),
    max_inflight: Math.max(0, Math.floor(Number(t?.max_inflight) || 0)),
  }));
  return {
    concurrency_limit: {
      enabled: limit.enabled === true,
      tiers,
    },
  };
}

function buildSortedPreviewTiers(tiers: ConcurrencyTierItem[]): ConcurrencyTierItem[] {
  return [...tiers]
    .map((t) => ({
      max_available:
        t?.max_available === undefined ||
        t?.max_available === null ||
        (t?.max_available as unknown) === '' ||
        !Number.isFinite(Number(t.max_available))
          ? null
          : Math.max(0, Number(t.max_available)),
      max_inflight: Math.max(0, Math.floor(Number(t?.max_inflight) || 0)),
    }))
    .sort((a, b) => {
      if (a.max_available !== null && b.max_available !== null) {
        return a.max_available - b.max_available;
      }
      if (a.max_available !== null) return -1;
      if (b.max_available !== null) return 1;
      return 0;
    });
}

const SiteAdvancedApiSecurityTab: React.FC = () => {
  const { message } = App.useApp();
  const isLight = useThemeStore((state) => state.themeMode === 'light');
  const { settings } = useSettingsStore();
  const currencyUnit = settings?.currency?.currency_unit || '元';
  const [form] = Form.useForm<SecurityConfigPayload>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const watchedLimit = Form.useWatch('concurrency_limit', form);
  const enabled = watchedLimit?.enabled === true;
  const previewTiers = buildSortedPreviewTiers(
    Array.isArray(watchedLimit?.tiers) && watchedLimit.tiers.length > 0
      ? watchedLimit.tiers
      : DEFAULT_CONCURRENCY_TIERS,
  );
  const hasCatchAllTier = previewTiers.some((t) => t.max_available === null);

  const fetchSecurityConfig = useCallback(async () => {
    try {
      const res = (await request.get(
        '/plugins/site-advanced-api/admin/security-config',
      )) as RawSecurityConfigResponse;
      form.setFieldsValue(normalizeSecurityConfig(res));
    } catch {
      form.setFieldsValue(normalizeSecurityConfig(null));
    } finally {
      setLoading(false);
    }
  }, [form]);

  useEffect(() => {
    void fetchSecurityConfig();
  }, [fetchSecurityConfig]);

  const handleReload = () => {
    setLoading(true);
    void fetchSecurityConfig();
  };

  const handleSave = async (values: SecurityConfigPayload) => {
    setSaving(true);
    try {
      const payload = dumpSecurityConfig(values);
      const saved = (await request.put(
        '/plugins/site-advanced-api/admin/security-config',
        payload,
      )) as RawSecurityConfigResponse;
      form.setFieldsValue(normalizeSecurityConfig(saved));
      message.success('接口调用安全配置已保存');
    } catch {
      /* 全局拦截器统一提示错误 */
    } finally {
      setSaving(false);
    }
  };

  const cardStyle: React.CSSProperties = {
    background: isLight ? '#fff' : '#141414',
    borderRadius: 8,
    border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
    padding: 20,
    marginBottom: 16,
  };

  if (loading) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', minHeight: 240 }}>
        <Spin />
      </div>
    );
  }

  return (
    <div style={{ maxWidth: 760 }}>
      <Alert
        type="info"
        showIcon
        icon={<SafetyCertificateOutlined />}
        style={{ marginBottom: 16 }}
        message="根据账户真实有效可用额（现金余额 + 平台赠送金 + 授信额度）动态分配开放高级接口（/api/open/v1/*）的最大并发请求数；同一账户名下多把密钥共享总并发池，保存后即时生效。"
      />

      <Form
        form={form}
        layout="vertical"
        initialValues={normalizeSecurityConfig(null)}
        onFinish={handleSave}
      >
        <div style={cardStyle}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 12,
              flexWrap: 'wrap',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <Text strong style={{ fontSize: 14.5, color: isLight ? '#1f2937' : '#fff' }}>
                低余额限制高级接口并发数
              </Text>
              <Form.Item
                name={['concurrency_limit', 'enabled']}
                valuePropName="checked"
                noStyle
              >
                <Switch checkedChildren="开" unCheckedChildren="关" />
              </Form.Item>
            </div>
            <Button
              size="small"
              icon={<ReloadOutlined />}
              onClick={handleReload}
              disabled={saving}
            >
              刷新
            </Button>
          </div>

          <Text
            type="secondary"
            style={{ display: 'block', marginTop: 6, fontSize: 12.5, lineHeight: 1.6 }}
          >
            统一控制全部开放高级接口（令牌管理、模型与价格查询）；可用额低于所填金额时按对应档位限制最大在途并发请求数，「可用额低于」留空代表其余更高余额档位，路数填 0=不限制。开启后可用额 ≤ 0 的账户自动收敛为最多 1 路串行。
          </Text>

          <Divider
            style={{
              borderColor: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)',
              margin: '14px 0',
            }}
          />

          <div
            style={{
              padding: '12px 14px',
              border: '1px solid rgba(128,128,128,0.18)',
              borderRadius: 8,
            }}
          >
            <Form.List name={['concurrency_limit', 'tiers']}>
              {(fields, { add, remove }) => (
                <>
                  <div style={{ display: 'flex', gap: 10, marginBottom: 6, paddingRight: 32 }}>
                    <Text type="secondary" style={{ fontSize: 12, width: 180 }}>
                      可用额低于（{currencyUnit}）
                    </Text>
                    <Text type="secondary" style={{ fontSize: 12, width: 180 }}>
                      最大并发路数
                    </Text>
                  </div>
                  {fields.map(({ key, name, ...restField }) => (
                    <div
                      key={key}
                      style={{
                        display: 'flex',
                        gap: 10,
                        alignItems: 'flex-start',
                        marginBottom: 8,
                      }}
                    >
                      <Form.Item
                        {...restField}
                        name={[name, 'max_available']}
                        style={{ marginBottom: 0, width: 180 }}
                      >
                        <InputNumber
                          min={0}
                          step={1}
                          style={{ width: '100%' }}
                          placeholder="其余则留空"
                        />
                      </Form.Item>
                      <Form.Item
                        {...restField}
                        name={[name, 'max_inflight']}
                        style={{ marginBottom: 0, width: 180 }}
                        rules={[{ required: true, message: '必填' }]}
                      >
                        <InputNumber
                          min={0}
                          step={1}
                          style={{ width: '100%' }}
                          placeholder="0=不限制"
                        />
                      </Form.Item>
                      <Button
                        type="text"
                        danger
                        icon={<DeleteOutlined />}
                        disabled={fields.length <= 1}
                        onClick={() => remove(name)}
                        style={{ marginTop: 2 }}
                      />
                    </div>
                  ))}
                  <Button
                    type="dashed"
                    size="small"
                    icon={<PlusOutlined />}
                    onClick={() => add({ max_available: 20, max_inflight: 1 })}
                    style={{ marginTop: 2 }}
                  >
                    新增档
                  </Button>
                </>
              )}
            </Form.List>
          </div>

          {/* 实时生效阶梯预览 */}
          <div style={{ marginTop: 14 }}>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 6 }}>
              当前生效策略预览：
            </Text>
            {enabled ? (
              <Space size={[6, 6]} wrap>
                <Tag style={{ margin: 0 }}>
                  可用额 ≤ 0 {currencyUnit} → 最多 1 路串行
                </Tag>
                {previewTiers.map((tier, idx) => {
                  const condLabel =
                    tier.max_available === null
                      ? '其余更高余额'
                      : `可用额 < ${tier.max_available} ${currencyUnit}`;
                  const capLabel =
                    tier.max_inflight > 0 ? `最大 ${tier.max_inflight} 路并发` : '不限制并发';
                  return (
                    <Tag key={`${tier.max_available ?? 'else'}-${idx}`} color="blue" style={{ margin: 0 }}>
                      {condLabel} → {capLabel}
                    </Tag>
                  );
                })}
                {!hasCatchAllTier && (
                  <Tag color="green" style={{ margin: 0 }}>
                    其余更高余额 → 不限制并发
                  </Tag>
                )}
              </Space>
            ) : (
              <Tag style={{ margin: 0 }}>
                已关闭余额并发阶梯限制（仅对穿仓欠费账户保护性收敛为 1 路串行）
              </Tag>
            )}
          </div>

          <div style={{ marginTop: 20 }}>
            <Button type="primary" htmlType="submit" icon={<SaveOutlined />} loading={saving}>
              保存配置
            </Button>
          </div>
        </div>
      </Form>
    </div>
  );
};

export default SiteAdvancedApiSecurityTab;
