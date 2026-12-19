/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Card, Form, Switch, InputNumber, Button, message, Typography, Radio, Space, Spin, Divider, Select } from 'antd';
import { useTranslation } from 'react-i18next';
import { SaveOutlined, GiftOutlined, PlusOutlined, DeleteOutlined } from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import useSettingsStore from '../../../store/settings';
import type { MarketingSettings, UserLevel } from '../../../types';
import { useThemeStore } from '../../../store/theme';

const { Title, Text } = Typography;

const RegistrationGifts: React.FC = () => {
  const { themeMode } = useThemeStore();
  const _isLight = themeMode === 'light';
  const { t } = useTranslation();
  const [form] = Form.useForm();
  const { settings, fetchSettings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [giftMode, setGiftMode] = useState<'fixed' | 'random'>('fixed');
  const [userLevels, setUserLevels] = useState<UserLevel[]>([]);

  useEffect(() => {
    loadSettings();
  }, []);

  const loadSettings = async () => {
    try {
      setLoading(true);
      const [response, levelsResp] = await Promise.all([
        request.get('/settings/full') as any,
        (request.get('/user_levels') as unknown as Promise<{ data?: UserLevel[] }>).catch(() => ({ data: [] })),
      ]);
      setUserLevels(levelsResp?.data || []);
      
      const marketing = response.marketing || {
        enable_registration_gift: false,
        gift_unique_ip: true,
        gift_unique_ip_hours: 48,
        gift_mode: 'fixed',
        fixed_amount: 0,
        min_amount: 0,
        max_amount: 0,
        enable_recharge_level_upgrade: false,
        recharge_upgrade_basis: 'single',
        recharge_upgrade_allowed_groups: [],
        recharge_upgrade_rules: [],
      };

      const defaultBasis = marketing.recharge_upgrade_basis === 'cumulative' ? 'cumulative' : 'single';
      setGiftMode(marketing.gift_mode || 'fixed');
      form.setFieldsValue({
        enable_registration_gift: !!marketing.enable_registration_gift,
        gift_unique_ip: marketing.gift_unique_ip ?? true,
        gift_unique_ip_hours: marketing.gift_unique_ip_hours ?? 48,
        gift_mode: marketing.gift_mode || 'fixed',
        fixed_amount: marketing.fixed_amount,
        min_amount: marketing.min_amount,
        max_amount: marketing.max_amount,
        enable_recharge_level_upgrade: !!marketing.enable_recharge_level_upgrade,
        recharge_upgrade_basis: defaultBasis,
        recharge_upgrade_allowed_groups: Array.isArray(marketing.recharge_upgrade_allowed_groups)
          ? marketing.recharge_upgrade_allowed_groups
          : [],
        recharge_upgrade_rules: Array.isArray(marketing.recharge_upgrade_rules)
          ? marketing.recharge_upgrade_rules.map((r: any) => ({
              rule_type: r?.rule_type === 'cumulative' || r?.rule_type === 'single' ? r.rule_type : defaultBasis,
              min_amount: r?.min_amount,
              target_group_key: r?.target_group_key,
            }))
          : [],
      });
    } catch (error) {
      console.error('Failed to load settings:', error);
    } finally {
      setLoading(false);
    }
  };

  const onFinish = async (values: MarketingSettings) => {
    const rawRules = Array.isArray(values.recharge_upgrade_rules) ? values.recharge_upgrade_rules : [];
    const cleanedRules = rawRules
      .filter((r) => r && Number(r.min_amount) > 0 && String(r.target_group_key || '').trim() !== '')
      .map((r) => ({
        rule_type: (r.rule_type === 'cumulative' ? 'cumulative' : 'single') as 'single' | 'cumulative',
        min_amount: Number(r.min_amount),
        target_group_key: String(r.target_group_key).trim(),
      }));

    if (values.enable_recharge_level_upgrade && cleanedRules.length === 0) {
      message.warning(t('marketing.recharge_rules_required', '请至少配置一条有效的充值直升阶梯规则'));
      return;
    }

    setSaving(true);
    try {
      const payload: MarketingSettings = {
        ...values,
        recharge_upgrade_basis: values.recharge_upgrade_basis === 'cumulative' ? 'cumulative' : 'single',
        recharge_upgrade_allowed_groups: Array.isArray(values.recharge_upgrade_allowed_groups)
          ? values.recharge_upgrade_allowed_groups
          : [],
        recharge_upgrade_rules: cleanedRules,
      };
      await request.post('/settings', { marketing: payload });
      message.success(t('marketing.save_success'));
      fetchSettings(); // Refresh global state if needed
    } catch (error) {
      console.error('Failed to save settings:', error);
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <Card bordered={false}>
        <div style={{ textAlign: 'center', padding: '50px' }}>
          <Spin size="large" />
        </div>
      </Card>
    );
  }

  return (
    <Card bordered={false} style={{ borderRadius: 12, boxShadow: '0 2px 8px rgba(0,0,0,0.06)' }}>
      <div style={{ marginBottom: 24, display: 'flex', alignItems: 'center', gap: 12 }}>
        <div style={{ 
          width: 48, height: 48, borderRadius: 12, 
          background: 'rgba(22, 119, 255, 0.1)', 
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          color: '#1677ff', fontSize: 24
        }}>
          <GiftOutlined />
        </div>
        <div>
          <Title level={4} style={{ margin: 0 }}>{t('marketing.registration_gift_title')}</Title>
          <Text type="secondary">{t('menu.marketing')}</Text>
        </div>
      </div>
      
      <Divider />

      <Form
        form={form}
        layout="vertical"
        onFinish={onFinish}
        initialValues={{
          gift_mode: 'fixed',
          gift_unique_ip: true,
          gift_unique_ip_hours: 48,
          enable_recharge_level_upgrade: false,
          recharge_upgrade_basis: 'single',
          recharge_upgrade_allowed_groups: [],
          recharge_upgrade_rules: [],
        }}
        style={{ maxWidth: 680 }}
      >
        <Form.Item label={t('marketing.enable_gift')}>
          <Form.Item name="enable_registration_gift" valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
        </Form.Item>

        <Form.Item
          label={t('marketing.gift_unique_ip', '同一个IP注册不重复赠送')}
          extra={<Text type="secondary">{t('marketing.gift_unique_ip_desc', '开启后，同一 IP 在设定时间内重复注册不重复发放注册赠送金（默认 48 小时）')}</Text>}
        >
          <Space size={16} align="center">
            <Form.Item name="gift_unique_ip" valuePropName="checked" noStyle>
              <Switch />
            </Form.Item>
            <Form.Item dependencies={['gift_unique_ip']} noStyle>
              {({ getFieldValue }) =>
                getFieldValue('gift_unique_ip') ? (
                  <Form.Item name="gift_unique_ip_hours" noStyle initialValue={48}>
                    <InputNumber
                      min={1}
                      max={87600}
                      precision={0}
                      addonAfter={t('marketing.gift_unique_ip_hours_unit', '小时内不重复赠送')}
                      style={{ width: 220 }}
                    />
                  </Form.Item>
                ) : null
              }
            </Form.Item>
          </Space>
        </Form.Item>

        <Form.Item dependencies={['enable_registration_gift']} noStyle>
          {({ getFieldValue }) => {
            const isEnabled = getFieldValue('enable_registration_gift');
            if (!isEnabled) return null;

            return (
              <div style={{ 
                background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)', 
                padding: '24px', 
                borderRadius: '8px',
                border: '1px solid rgba(255,255,255,0.05)',
                marginTop: 24 
              }}>
                <Form.Item
                  name="gift_mode"
                  label={t('marketing.gift_mode')}
                  rules={[{ required: true }]}
                >
                  <Radio.Group onChange={(e) => setGiftMode(e.target.value)} buttonStyle="solid">
                    <Radio.Button value="fixed">{t('marketing.mode_fixed')}</Radio.Button>
                    <Radio.Button value="random">{t('marketing.mode_random')}</Radio.Button>
                  </Radio.Group>
                </Form.Item>

                {giftMode === 'fixed' && (
                  <Form.Item
                    name="fixed_amount"
                    label={t('marketing.fixed_amount')}
                    rules={[{ required: true }]}
                  >
                    <InputNumber min={0} step={0.1} precision={6} style={{ width: '100%' }} size="large" />
                  </Form.Item>
                )}

                {giftMode === 'random' && (
                  <Space style={{ width: '100%' }} align="start">
                    <Form.Item
                      name="min_amount"
                      label={t('marketing.min_amount')}
                      rules={[{ required: true }]}
                      style={{ width: '100%' }}
                    >
                      <InputNumber min={0} step={0.1} precision={3} style={{ width: '100%' }} size="large" />
                    </Form.Item>
                    <Form.Item
                      name="max_amount"
                      label={t('marketing.max_amount')}
                      rules={[{ required: true }]}
                      style={{ width: '100%' }}
                    >
                      <InputNumber min={0} step={0.1} precision={3} style={{ width: '100%' }} size="large" />
                    </Form.Item>
                  </Space>
                )}
              </div>
            );
          }}
        </Form.Item>

        <Divider />

        <Form.Item
          label={t('marketing.enable_recharge_upgrade', '开启充值直升用户等级')}
          extra={
            <Text type="secondary">
              {t(
                'marketing.enable_recharge_upgrade_desc',
                '开启后，用户在线支付充值达到设定门槛时将自动升级到指定的用户等级，并同步写入用户详细等级变更记录'
              )}
            </Text>
          }
        >
          <Form.Item name="enable_recharge_level_upgrade" valuePropName="checked" noStyle>
            <Switch
              onChange={(checked) => {
                const currentRules = form.getFieldValue('recharge_upgrade_rules') || [];
                if (checked && currentRules.length === 0) {
                  form.setFieldsValue({
                    recharge_upgrade_rules: [
                      { rule_type: 'single', min_amount: 100, target_group_key: undefined },
                    ],
                  });
                }
              }}
            />
          </Form.Item>
        </Form.Item>

        <Form.Item dependencies={['enable_recharge_level_upgrade']} noStyle>
          {({ getFieldValue }) => {
            const isUpgradeEnabled = getFieldValue('enable_recharge_level_upgrade');
            if (!isUpgradeEnabled) return null;

            return (
              <div
                style={{
                  background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)',
                  padding: '24px',
                  borderRadius: '8px',
                  border: '1px solid rgba(255,255,255,0.05)',
                  marginTop: 16,
                }}
              >
                <Form.Item
                  name="recharge_upgrade_allowed_groups"
                  label={t('marketing.recharge_allowed_groups', '额外允许升级的原等级')}
                  extra={
                    <Text type="secondary">
                      {t(
                        'marketing.recharge_allowed_groups_desc',
                        '默认注册等级始终允许升级；若用户已处于其他非默认等级，仅在下方勾选列表内或低于当前充值阶梯时才会升级，防止误将高阶或专属等级降级'
                      )}
                    </Text>
                  }
                >
                  <Select
                    mode="multiple"
                    allowClear
                    placeholder={t(
                      'marketing.recharge_allowed_groups_placeholder',
                      '可选：勾选除默认等级外允许被升级的原用户等级'
                    )}
                    options={userLevels
                      .filter((lvl) => lvl.is_default !== 1 && lvl.group_key !== 'default')
                      .map((lvl) => ({
                        label: `${lvl.name} (${lvl.group_key})`,
                        value: lvl.group_key,
                      }))}
                  />
                </Form.Item>

                <Form.Item
                  label={t('marketing.recharge_upgrade_rules', '充值直升阶梯规则')}
                  extra={
                    <Text type="secondary">
                      {t(
                        'marketing.recharge_upgrade_rules_desc',
                        '每条规则可选择「一次性充值（单笔达到该金额）」或「充值满（历史累计在线充值达到该金额）」，同时满足多条时自动按最高档门槛直升'
                      )}
                    </Text>
                  }
                  style={{ marginBottom: 0 }}
                >
                  <Form.List name="recharge_upgrade_rules">
                    {(fields, { add, remove }) => (
                      <Space vertical size={12} style={{ width: '100%' }}>
                        {fields.map(({ key, name, ...restField }) => (
                          <div
                            key={key}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 10,
                              flexWrap: 'wrap',
                            }}
                          >
                            <Form.Item
                              {...restField}
                              name={[name, 'rule_type']}
                              initialValue="single"
                              style={{ marginBottom: 0, flex: '0 0 130px' }}
                            >
                              <Select
                                options={[
                                  {
                                    label: t('marketing.recharge_rule_type_single', '一次性充值'),
                                    value: 'single',
                                  },
                                  {
                                    label: t('marketing.recharge_rule_type_cumulative', '充值满'),
                                    value: 'cumulative',
                                  },
                                ]}
                              />
                            </Form.Item>
                            <Form.Item
                              {...restField}
                              name={[name, 'min_amount']}
                              rules={[{ required: true, message: t('marketing.recharge_amount_required', '请输入充值金额') }]}
                              style={{ marginBottom: 0, flex: '0 0 160px' }}
                            >
                              <InputNumber
                                min={0.01}
                                step={10}
                                precision={2}
                                addonBefore={currencySymbol}
                                placeholder="100"
                                style={{ width: '100%' }}
                              />
                            </Form.Item>
                            <Text type="secondary">→</Text>
                            <Form.Item
                              {...restField}
                              name={[name, 'target_group_key']}
                              rules={[{ required: true, message: t('marketing.target_level_required', '请选择目标用户等级') }]}
                              style={{ marginBottom: 0, flex: '1 1 220px' }}
                            >
                              <Select
                                placeholder={t(
                                  'marketing.recharge_rule_target_placeholder',
                                  '选择直升目标用户等级'
                                )}
                                options={userLevels
                                  .filter((lvl) => lvl.is_default !== 1 && lvl.group_key !== 'default')
                                  .map((lvl) => ({
                                    label: t('marketing.level_discount_option', '{{name}} ({{key}} · 折扣 {{discount}}x)', {
                                      name: lvl.name,
                                      key: lvl.group_key,
                                      discount: lvl.discount,
                                    }),
                                    value: lvl.group_key,
                                  }))}
                              />
                            </Form.Item>
                            <Button
                              type="text"
                              danger
                              icon={<DeleteOutlined />}
                              onClick={() => remove(name)}
                            />
                          </div>
                        ))}
                        <Button
                          type="dashed"
                          onClick={() =>
                            add({ rule_type: 'single', min_amount: 100, target_group_key: undefined })
                          }
                          icon={<PlusOutlined />}
                          block
                        >
                          {t('marketing.add_recharge_rule', '添加阶梯规则')}
                        </Button>
                      </Space>
                    )}
                  </Form.List>
                </Form.Item>
              </div>
            );
          }}
        </Form.Item>

        <Form.Item style={{ marginTop: 24 }}>
          <Button type="primary" htmlType="submit" icon={<SaveOutlined />} loading={saving} size="large">
            {t('common.save')}
          </Button>
        </Form.Item>
      </Form>
    </Card>
  );
};

export default RegistrationGifts;
