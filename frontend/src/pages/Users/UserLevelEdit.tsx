/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Card, Form, Input, InputNumber, Button, message, Space, Tabs, Spin, Switch, Radio, Checkbox, Row, Col, Select, Tag } from 'antd';
import { SaveOutlined, ArrowLeftOutlined, KeyOutlined, FileTextOutlined, SettingOutlined, EyeOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useParams, useNavigate } from 'react-router-dom';
import { pinyin } from 'pinyin-pro';
import { adminRequest as request } from '../../utils/request';
import { formatRate } from '../../utils/timeMultipliers';
import {
  DISC_SITE_FLOOR,
  MULTI_DISCOUNT_VALUES,
  decodeDiscountOptions,
  encodeDiscountOptions,
} from '../../utils/userLevelDiscount';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import type { UserLevel } from '../../types';

const { TabPane } = Tabs;

const UserLevelEdit: React.FC = () => {
  const { t } = useTranslation();
  const { actionId } = useParams<{ actionId: string }>();
  const navigate = useNavigate();
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = canEditAdminMenu(currentUser, 'users', 'users.levels');
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const currencyUnit = settings?.currency?.currency_unit || t('common.currency_unit', '元');
  const DISCOUNT_OPTIONS: { label: string; value: number; desc: string; exclusive?: boolean }[] = [
    {
      label: t('user_levels.discount_opt_level_label', '用户等级折扣'),
      value: 1,
      desc: t('user_levels.discount_opt_level_desc', '使用下方设置的「等级折扣倍率」参与计算'),
    },
    {
      label: t('user_levels.discount_opt_user_model_label', '用户模型折扣'),
      value: 2,
      desc: t('user_levels.discount_opt_user_model_desc', '用户在「普通用户列表 → 编辑 → 模型折扣」中单独配置的模型倍率'),
    },
    {
      label: t('user_levels.discount_opt_site_model_label', '模型全站折扣'),
      value: 4,
      desc: t('user_levels.discount_opt_site_model_desc', '模型在「模型管理」中开启的全站公开折扣与时段折扣'),
    },
    {
      label: t('user_levels.discount_opt_channel_label', '上游渠道倍率'),
      value: 8,
      desc: t('user_levels.discount_opt_channel_desc', '渠道在「模型渠道」中配置的分组倍率（默认常为 1.00x）'),
    },
    {
      label: t('user_levels.discount_opt_site_floor_label', '模型站点折扣限价'),
      value: DISC_SITE_FLOOR,
      exclusive: true,
      desc: t(
        'user_levels.discount_opt_site_floor_desc',
        '直接按模型「API 折扣限价」收费（含聊天缓存读取独立限价、时段/限时与 Seedance 2 分辨率限价）；未开启 API 折扣限价的模型按模型刊例价或全站折扣正常收费。仅支持单选，勾选后自动取消其他 4 项'
      ),
    },
  ];
  const DISCOUNT_PRESETS: { key: string; label: string; values: number[]; tip: string }[] = [
    {
      key: 'all',
      label: t('user_levels.preset_all_label', '全享最低优惠（默认）'),
      values: [1, 2, 4, 8],
      tip: t('user_levels.preset_all_tip', '4 项全部参与，哪个倍率最低就按哪个算'),
    },
    {
      key: 'level_only',
      label: t('user_levels.preset_level_only_label', '强制仅按本等级倍率'),
      values: [1],
      tip: t('user_levels.preset_level_only_tip', '无视模型全站折扣、用户单模型折扣与渠道倍率，严格按下方等级倍率收费（适合固定加价如 2x 或固定折扣）'),
    },
    {
      key: 'level_and_user',
      label: t('user_levels.preset_level_and_user_label', '仅等级 + 用户专属模型折扣'),
      values: [1, 2],
      tip: t('user_levels.preset_level_and_user_tip', '不享受模型全站促销与渠道倍率，只在等级倍率与用户专属模型折扣之间取低'),
    },
    {
      key: 'site_floor_only',
      label: t('user_levels.preset_site_floor_label', '仅按站点折扣限价'),
      values: [DISC_SITE_FLOOR],
      tip: t('user_levels.preset_site_floor_tip', '单选互斥：已开 API 折扣限价的模型直接按限价收费（含缓存读取与分辨率限价），未开限价按刊例价或全站折扣收费'),
    },
    {
      key: 'none',
      label: t('user_levels.preset_none_label', '不享受任何折扣（1.00x 原价）'),
      values: [],
      tip: t('user_levels.preset_none_tip', '全部关闭，所有模型统一按 1.00x 原价收费'),
    },
  ];
  const [form] = Form.useForm();
  const marketingEnabled = Form.useWatch('marketing_enabled', form);
  const watchedName = Form.useWatch('name', form);
  const watchedDescription = Form.useWatch('description', form);
  const watchedInviteTargetGroupKey = Form.useWatch('invite_target_group_key', form);
  const watchedInviteDurationMode = Form.useWatch('invite_target_duration_mode', form) || 'permanent';
  const watchedInviteDurationDays = Form.useWatch('invite_target_duration_days', form);
  const watchedInviteDurationHours = Form.useWatch('invite_target_duration_hours', form);
  const selectedDiscounts: number[] = Form.useWatch('discount_options', form) || [];
  const watchedDiscount = Form.useWatch('discount', form);
  const discountNum = Number.isFinite(Number(watchedDiscount)) && Number(watchedDiscount) > 0 ? Number(watchedDiscount) : 1.0;
  const isSiteFloorOnly = selectedDiscounts.includes(DISC_SITE_FLOOR);
  const isAllDiscountsSelected = !isSiteFloorOnly && selectedDiscounts.length === MULTI_DISCOUNT_VALUES.length;
  const isIndeterminateDiscounts = !isSiteFloorOnly && selectedDiscounts.length > 0 && selectedDiscounts.length < MULTI_DISCOUNT_VALUES.length;
  const isLevelDiscountSelected = !isSiteFloorOnly && selectedDiscounts.includes(1);
  const isLevelOnlyLocked = !isSiteFloorOnly && selectedDiscounts.length === 1 && selectedDiscounts[0] === 1;
  const isSurchargeDiluted = isLevelDiscountSelected && discountNum > 1 && selectedDiscounts.length > 1;
  const isMarketingActive = Boolean(marketingEnabled);
  const marketingEditable = canEdit && isMarketingActive;

  const applyDiscountOptions = (next: number[]) => {
    if (!canEdit) return;
    const sorted = next.includes(DISC_SITE_FLOOR)
      ? [DISC_SITE_FLOOR]
      : MULTI_DISCOUNT_VALUES.filter(v => next.includes(v));
    form.setFieldValue('discount_options', sorted);
    if (!sorted.includes(1)) {
      const cur = form.getFieldValue('discount');
      if (cur === undefined || cur === null || Number(cur) <= 0) {
        form.setFieldValue('discount', 1.0);
      }
      form.validateFields(['discount']).catch(() => {});
    }
  };
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [marketingToggleLoading, setMarketingToggleLoading] = useState(false);
  const [groupKeyManuallyEdited, setGroupKeyManuallyEdited] = useState(false);
  const [allLevels, setAllLevels] = useState<UserLevel[]>([]);
  const isAdd = actionId === 'new';

  const defaultLevel = allLevels.find((l) => l.is_default === 1);
  const defaultOpts = defaultLevel ? decodeDiscountOptions(defaultLevel.discount_type) : [1];
  const defaultHasDisc = defaultOpts.includes(1);
  const defaultIsSiteFloor = defaultOpts.includes(DISC_SITE_FLOOR);
  const notEnabledTag = t('user_levels.not_enabled_paren', ' (未启用)');
  const siteFloorRateTag = t('user_levels.site_floor_rate_tag', '按站点折扣限价');
  const defaultRateText = defaultLevel
    ? (defaultIsSiteFloor ? siteFloorRateTag : `${formatRate(Number(defaultLevel.discount ?? 1))}x${defaultHasDisc ? '' : notEnabledTag}`)
    : '1.00x';
  const defaultDescText = defaultLevel?.description?.trim() || '';
  const selfRateText = isSiteFloorOnly
    ? siteFloorRateTag
    : `${formatRate(discountNum)}x${isLevelDiscountSelected ? '' : notEnabledTag}`;
  const selfDescText = watchedDescription?.trim() || '';

  const followDefaultLabel = t('user_levels.follow_default_reg_level', '跟随系统默认注册等级');
  const currentNewLevelLabel = t('user_levels.current_new_level', '当前新建等级');
  const assignSelfLabel = t('user_levels.assign_to_self_level', '分配至本新建等级自身');
  const rateLabel = t('user_levels.rate_prefix', '倍率');
  const remarkColonLabel = t('user_levels.remark_prefix', '备注:');

  const inviteTargetLevelOptions = [
    {
      value: '',
      label: `${followDefaultLabel}${defaultLevel ? `（${defaultLevel.name} · ${rateLabel} ${defaultRateText}${defaultDescText ? ` · ${remarkColonLabel} ${defaultDescText}` : ''}）` : t('user_levels.not_specified_paren', '（不单独指定）')}`,
      titleText: `${followDefaultLabel}${defaultLevel ? t('user_levels.current_default_paren', '（当前默认：{{name}}）', { name: defaultLevel.name }) : ''}`,
      groupKey: defaultLevel?.group_key || '',
      rateText: defaultRateText,
      descText: defaultDescText,
      isDefault: false,
      isCurrent: false,
      searchText: `${followDefaultLabel} ${defaultLevel?.name || ''} ${defaultLevel?.group_key || ''} ${defaultRateText} ${defaultDescText}`.toLowerCase(),
    },
    ...(isAdd
      ? [
          {
            value: '__SELF__',
            label: `${watchedName?.trim() || currentNewLevelLabel} · ${rateLabel} ${selfRateText}${selfDescText ? ` · ${remarkColonLabel} ${selfDescText}` : ''} · ${assignSelfLabel}`,
            titleText: `${watchedName?.trim() || currentNewLevelLabel}（${assignSelfLabel}）`,
            groupKey: '',
            rateText: selfRateText,
            descText: selfDescText,
            isDefault: false,
            isCurrent: true,
            searchText: `${watchedName?.trim() || currentNewLevelLabel} ${selfRateText} ${selfDescText}`.toLowerCase(),
          },
        ]
      : []),
    ...allLevels.map((l) => {
      const opts = decodeDiscountOptions(l.discount_type);
      const hasDisc = opts.includes(1);
      const rateText = opts.includes(DISC_SITE_FLOOR)
        ? siteFloorRateTag
        : `${formatRate(Number(l.discount ?? 1))}x${hasDisc ? '' : notEnabledTag}`;
      const descText = l.description?.trim() || '';
      const isDef = l.is_default === 1;
      const isCur = !isAdd && String(l.id) === actionId;
      return {
        value: l.group_key,
        label: `${l.name} (${l.group_key}) · ${rateLabel} ${rateText}${descText ? ` · ${remarkColonLabel} ${descText}` : ''}${isDef ? ` · ${t('user_levels.default_register_tag', '默认注册')}` : ''}${isCur ? ` · ${t('user_levels.current_level_tag', '当前等级')}` : ''}`,
        titleText: l.name,
        groupKey: l.group_key,
        rateText,
        descText,
        isDefault: isDef,
        isCurrent: isCur,
        searchText: `${l.name} ${l.group_key} ${rateText} ${descText}`.toLowerCase(),
      };
    }),
  ];

  const generateGroupKey = (nameStr: string) => {
    if (!nameStr) return '';
    try {
      const py = pinyin(nameStr, { toneType: 'none', type: 'array' });
      const cleanPy = py.map(p => p.toLowerCase().replace(/[^a-z0-9]/g, '')).join('');
      return cleanPy || 'group_' + Date.now().toString().slice(-4);
    } catch (e) {
      return 'group_' + Date.now().toString().slice(-4);
    }
  };

  const handleNameChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (isAdd && !groupKeyManuallyEdited) {
      const newName = e.target.value;
      const key = generateGroupKey(newName);
      form.setFieldValue('group_key', key);
    }
  };

  useEffect(() => {
    if (isAdd) {
      setLoading(false);
      form.setFieldsValue({
        discount: 1.0,
        discount_options: MULTI_DISCOUNT_VALUES,
        commission_ratio: 0.0,
        commission_basis: 'consumption',
        commission_transfer_min: 0,
        commission_transfer_max: 0,
        invite_reward_inviter: 0.0,
        invite_reward_invitee: 0.0,
        daily_invite_limit: 10,
        marketing_enabled: false,
        invite_target_group_key: '',
        invite_target_duration_mode: 'permanent',
        invite_target_duration_days: 30,
        invite_target_duration_hours: 24,
        invite_allow_username_reg: false,
        invite_allow_email_reg: false,
        is_default: false,
        purchasable: false,
        max_token_count: 10,
        allow_view_log_details: true,
        sort_order: 0,
        invoice_enabled: false,
        team_enabled: false,
        team_max_owned: 2,
        team_max_joined: 5,
        team_max_members: 10,
      });
      (request.get('/user_levels') as unknown as Promise<{ data: UserLevel[] }>)
        .then((resp) => setAllLevels(resp?.data || []))
        .catch(() => {});
      return;
    }

    const fetchLevel = async () => {
      setLoading(true);
      try {
        const resp = await (request.get('/user_levels') as unknown as Promise<{ data: UserLevel[] }>);
        setAllLevels(resp.data || []);
        const level = resp.data.find((l: UserLevel) => String(l.id) === actionId);
        if (level) {
          form.setFieldsValue({
            ...level,
            discount_options: decodeDiscountOptions(level.discount_type),
            marketing_enabled: level.marketing_enabled === 1,
            invite_target_group_key: level.invite_target_group_key || '',
            invite_target_duration_mode: level.invite_target_duration_mode || 'permanent',
            invite_target_duration_days: level.invite_target_duration_days && level.invite_target_duration_days > 0 ? level.invite_target_duration_days : 30,
            invite_target_duration_hours: level.invite_target_duration_hours && level.invite_target_duration_hours > 0 ? level.invite_target_duration_hours : 24,
            invite_allow_username_reg: level.invite_allow_username_reg === 1,
            invite_allow_email_reg: level.invite_allow_email_reg === 1,
            commission_basis: level.commission_basis === 'recharge' ? 'recharge' : 'consumption',
            is_default: level.is_default === 1,
            purchasable: level.purchasable === 1,
            allow_view_log_details: level.allow_view_log_details === undefined ? true : level.allow_view_log_details === 1,
            invoice_enabled: level.invoice_enabled === 1,
            team_enabled: level.team_enabled === 1,
            team_max_owned: level.team_max_owned ?? 2,
            team_max_joined: level.team_max_joined ?? 5,
            team_max_members: level.team_max_members === -1 ? null : (level.team_max_members ?? 10),
          });
        } else {
          message.error(t('user_levels.not_found', '未找到对应等级记录'));
          navigate(`/${adminPath}/user-levels`);
        }
      } catch (e) {
        console.error(e);
      } finally {
        setLoading(false);
      }
    };

    fetchLevel();
  }, [actionId, form, isAdd, navigate]);

  useEffect(() => {
    if (isAdd && !canEdit) {
      message.warning(t('admin_perm.no_edit', '无编辑权限'));
      navigate(`/${adminPath}/user-levels`, { replace: true });
    }
  }, [isAdd, canEdit, adminPath, navigate, t]);

  const handleSave = async (values: any) => {
    if (!canEdit) return;
    setSaving(true);
    const { discount_options, ...restValues } = values;
    const rawDiscount = values.discount;
    const resolvedDiscount =
      rawDiscount === undefined || rawDiscount === null || Number.isNaN(Number(rawDiscount)) || Number(rawDiscount) <= 0
        ? 1.0
        : Number(rawDiscount);
    // Convert boolean switch back to number, guarding against undefined to prevent overwriting with 0
    const payload = {
      ...restValues,
      discount: resolvedDiscount,
      discount_type: discount_options === undefined ? undefined : encodeDiscountOptions(discount_options),
      marketing_enabled: values.marketing_enabled === undefined ? undefined : (values.marketing_enabled ? 1 : 0),
      invite_allow_username_reg: values.invite_allow_username_reg === undefined ? undefined : (values.invite_allow_username_reg ? 1 : 0),
      invite_allow_email_reg: values.invite_allow_email_reg === undefined ? undefined : (values.invite_allow_email_reg ? 1 : 0),
      is_default: values.is_default === undefined ? undefined : (values.is_default ? 1 : 0),
      purchasable: values.purchasable === undefined ? undefined : (values.purchasable ? 1 : 0),
      allow_view_log_details: values.allow_view_log_details === undefined ? undefined : (values.allow_view_log_details ? 1 : 0),
      invoice_enabled: values.invoice_enabled === undefined ? undefined : (values.invoice_enabled ? 1 : 0),
      team_enabled: values.team_enabled === undefined ? undefined : (values.team_enabled ? 1 : 0),
    };
    // 新建时自动生成 group_key
    if (isAdd && !payload.group_key) {
      payload.group_key = generateGroupKey(values.name || '');
    }
    if (!payload.group_key) {
      message.error(t('user_levels.group_key_required', '分组标识不能为空'));
      setSaving(false);
      return;
    }
    if (payload.invite_target_group_key === '__SELF__') {
      payload.invite_target_group_key = payload.group_key;
    } else if (payload.invite_target_group_key === undefined || payload.invite_target_group_key === null) {
      payload.invite_target_group_key = '';
    }
    const durMode = payload.invite_target_group_key
      ? (payload.invite_target_duration_mode || 'permanent')
      : 'permanent';
    payload.invite_target_duration_mode = durMode;
    payload.invite_target_duration_days = durMode === 'days' ? Math.max(1, Number(payload.invite_target_duration_days) || 30) : 0;
    payload.invite_target_duration_hours = durMode === 'hours' ? Math.max(1, Number(payload.invite_target_duration_hours) || 24) : 0;
    payload.team_max_members = typeof payload.team_max_members === 'number' ? payload.team_max_members : -1;
    try {
      if (isAdd) {
        await request.post('/user_levels', payload);
        message.success(t('user_levels.success'));
      } else {
        await request.put(`/user_levels/${actionId}`, payload);
        message.success(t('user_levels.success'));
      }
      navigate(`/${adminPath}/user-levels`);
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  /** 专属推广开关：编辑模式下切换即生效，无需点保存配置 */
  const handleMarketingEnabledChange = async (checked: boolean) => {
    if (!canEdit) return;
    form.setFieldValue('marketing_enabled', checked);
    if (isAdd) return;

    setMarketingToggleLoading(true);
    try {
      await request.put(`/user_levels/${actionId}`, {
        marketing_enabled: checked ? 1 : 0,
      });
      message.success(
        checked
          ? t('user_levels.marketing_enabled_toast', '专属推广模式已开启')
          : t('user_levels.marketing_disabled_toast', '专属推广模式已关闭')
      );
    } catch (e) {
      console.error(e);
      form.setFieldValue('marketing_enabled', !checked);
    } finally {
      setMarketingToggleLoading(false);
    }
  };

  if (loading) {
    return <div style={{ textAlign: 'center', marginTop: 100 }}><Spin size="large" /></div>;
  }

  return (
    <Card 
      title={
        <Space>
          <Button icon={<ArrowLeftOutlined />} onClick={() => navigate(`/${adminPath}/user-levels`)} />
          <span>
            {!canEdit
              ? t('user_levels.view_level', '查看用户等级')
              : isAdd
                ? t('user_levels.add_level')
                : t('user_levels.edit_level')}
          </span>
          {!canEdit && (
            <Tag icon={<EyeOutlined />} style={{ margin: 0 }}>
              {t('admin_perm.readonly_mode', '只读查看')}
            </Tag>
          )}
        </Space>
      }
      extra={
        canEdit ? (
          <Button type="primary" icon={<SaveOutlined />} onClick={() => form.submit()} loading={saving}>
            {t('user_levels.save_config', '保存配置')}
          </Button>
        ) : null
      }
      bordered={false}
    >
      <Form form={form} layout="vertical" disabled={!canEdit} onFinish={canEdit ? handleSave : undefined} style={{ maxWidth: 800 }}>
        <Tabs defaultActiveKey="1" type="card">
          <TabPane tab={t('user_levels.tab_basic', '等级基本信息')} key="1">
            <Form.Item name="name" label={t('user_levels.name')} rules={[{ required: true }]}>
              <Input placeholder={t('user_levels.name_placeholder', '输入等级呈现的中文名称')} onChange={handleNameChange} />
            </Form.Item>
            <Form.Item 
              name="group_key" 
              label={t('user_levels.group_key', '等级标志ID (Group Key)')} 
              rules={[{ required: true }]}
              extra={t('user_levels.group_key_extra', '辅助的英文字母等级标识符（如 vip1），创建后固定作为用户等级关联标识。')}
            >
              <Input 
                placeholder="e.g. vip, primary" 
                disabled={!canEdit || !isAdd}
                onChange={() => { if(isAdd) setGroupKeyManuallyEdited(true); }}
              />
            </Form.Item>
            <Form.Item name="discount_options" hidden>
              <Checkbox.Group options={DISCOUNT_OPTIONS.map(({ label, value }) => ({ label, value }))} />
            </Form.Item>
            <Form.Item
              label={
                <Space size={12} wrap>
                  <span>{t('user_levels.discount_usage_settings', '折扣使用设置')}</span>
                  {canEdit && (
                    <Checkbox
                      indeterminate={isIndeterminateDiscounts}
                      checked={isAllDiscountsSelected}
                      onChange={(e) => applyDiscountOptions(e.target.checked ? MULTI_DISCOUNT_VALUES : [])}
                    >
                      {t('common.select_all', '全选')}
                    </Checkbox>
                  )}
                </Space>
              }
            >
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {/* 快捷场景预设按钮 */}
                {canEdit && (
                  <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
                    <span style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginRight: 2 }}>{t('user_levels.quick_mode_label', '快捷模式：')}</span>
                    {DISCOUNT_PRESETS.map((preset) => {
                      const isMatched =
                        selectedDiscounts.length === preset.values.length &&
                        preset.values.every(v => selectedDiscounts.includes(v));
                      return (
                        <Button
                          key={preset.key}
                          size="small"
                          type={isMatched ? 'primary' : 'default'}
                          ghost={isMatched}
                          style={{ fontSize: 12, borderRadius: 6 }}
                          title={preset.tip}
                          onClick={() => applyDiscountOptions(preset.values)}
                        >
                          {preset.label}
                        </Button>
                      );
                    })}
                  </div>
                )}

                {/* 5 个折扣维度可视化说明卡片（第 5 项单选互斥） */}
                <Row gutter={[10, 10]}>
                  {DISCOUNT_OPTIONS.map((item) => {
                    const checked = selectedDiscounts.includes(item.value);
                    return (
                      <Col xs={24} sm={item.exclusive ? 24 : 12} key={item.value}>
                        <div
                          onClick={canEdit ? () => {
                            if (item.exclusive) {
                              applyDiscountOptions(checked ? [] : [item.value]);
                              return;
                            }
                            const base = selectedDiscounts.filter(v => v !== DISC_SITE_FLOOR);
                            const next = checked
                              ? base.filter(v => v !== item.value)
                              : [...base, item.value];
                            applyDiscountOptions(next);
                          } : undefined}
                          style={{
                            padding: '10px 12px',
                            borderRadius: 8,
                            cursor: canEdit ? 'pointer' : 'default',
                            opacity: canEdit ? 1 : 0.85,
                            transition: 'all 0.2s',
                            border: checked
                              ? '1px solid var(--ant-color-primary, #1677ff)'
                              : '1px solid var(--ant-color-border, rgba(128,128,128,0.22))',
                            background: checked
                              ? 'var(--ant-color-primary-bg, rgba(22, 119, 255, 0.08))'
                              : 'rgba(128, 128, 128, 0.03)',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                            <Space size={8} wrap>
                              <Checkbox checked={checked} style={{ pointerEvents: 'none' }} />
                              <span style={{ fontWeight: 600, fontSize: 13 }}>
                                {item.label}
                                {item.value === 1 && checked ? ` (${formatRate(discountNum)}x)` : ''}
                              </span>
                              {item.exclusive && (
                                <span
                                  style={{
                                    fontSize: 11,
                                    padding: '0px 6px',
                                    borderRadius: 4,
                                    fontWeight: 500,
                                    color: 'var(--ant-color-warning, #d48806)',
                                    background: 'rgba(250, 173, 20, 0.14)',
                                  }}
                                >
                                  {t('user_levels.discount_opt_exclusive_tag', '仅单选')}
                                </span>
                              )}
                            </Space>
                            <span
                              style={{
                                fontSize: 11,
                                padding: '1px 6px',
                                borderRadius: 4,
                                fontWeight: 500,
                                color: checked ? 'var(--ant-color-primary, #1677ff)' : 'var(--ant-color-text-quaternary, #8c8c8c)',
                                background: checked ? 'rgba(22, 119, 255, 0.12)' : 'rgba(128, 128, 128, 0.1)',
                              }}
                            >
                              {checked ? t('user_levels.discount_participating', '参与计算') : t('user_levels.discount_ignored', '已忽略')}
                            </span>
                          </div>
                          <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginTop: 4, paddingLeft: 24, lineHeight: 1.4 }}>
                            {item.desc}
                          </div>
                        </div>
                      </Col>
                    );
                  })}
                </Row>

                {/* 实时计费效果说明与防呆提示 */}
                {isSurchargeDiluted ? (
                  <div
                    style={{
                      padding: '10px 12px',
                      borderRadius: 8,
                      border: '1px solid rgba(250, 173, 20, 0.45)',
                      background: 'rgba(250, 173, 20, 0.08)',
                      fontSize: 12,
                      lineHeight: 1.6,
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                      <span style={{ color: 'var(--ant-color-warning, #faad14)', fontWeight: 600 }}>
                        {t('user_levels.surcharge_warning_title', '⚠️ 注意：当前设置了加价倍率 {{rate}}x，但同时勾选了其他折扣项！', { rate: formatRate(discountNum) })}
                      </span>
                      {canEdit && (
                        <Button
                          size="small"
                          type="primary"
                          onClick={() => applyDiscountOptions([1])}
                          style={{ fontSize: 12 }}
                        >
                          {t('user_levels.lock_rate_btn', '一键锁定仅按 {{rate}}x 计费', { rate: formatRate(discountNum) })}
                        </Button>
                      )}
                    </div>
                    <div style={{ color: 'var(--ant-color-text-secondary)', marginTop: 4 }}>
                      {t('user_levels.surcharge_warning_desc', '系统在已勾选项中自动取最低值结算。若同时勾选「上游渠道倍率（常为 1.00x）」「模型全站折扣」或「用户模型折扣」，实际计费会被拉低至 1.00x 或更低！若您希望哪怕模型有折扣或给用户配了专属折扣也强制按 {{rate}}x 收费，请只勾选「用户等级折扣」一项。', { rate: formatRate(discountNum) })}
                    </div>
                  </div>
                ) : (
                  <div
                    style={{
                      padding: '10px 12px',
                      borderRadius: 8,
                      border: '1px solid var(--ant-color-border-secondary, rgba(128,128,128,0.18))',
                      background: 'rgba(128, 128, 128, 0.04)',
                      fontSize: 12,
                      lineHeight: 1.6,
                    }}
                  >
                    {selectedDiscounts.length === 0 ? (
                      <span style={{ color: 'var(--ant-color-warning, #faad14)' }}>
                        <strong>{t('user_levels.effect_none_title', '当前生效效果（原价计费）：')}</strong>
                        {t('user_levels.effect_none_desc', '折扣项已全部忽略，该等级用户调用所有模型统一按 1.00x 原价收费（若模型折扣限价高于 1.00x 则按限价兜底）。')}
                      </span>
                    ) : isSiteFloorOnly ? (
                      <span>
                        <strong style={{ color: 'var(--ant-color-primary, #1677ff)' }}>
                          {t('user_levels.effect_site_floor_title', '当前生效效果（仅按模型站点折扣限价计费 · 单选互斥）：')}
                        </strong>
                        {t('user_levels.effect_site_floor_desc', '已忽略用户等级倍率、用户专属模型折扣、模型全站折扣与上游渠道倍率。开启「API 折扣限价」的模型直接按对应限价收费（聊天缓存读取独立限价、时段/限时与 Seedance 2 分辨率限价同步生效）；未开启 API 折扣限价的模型直接按模型刊例原价或全站折扣正常收费。')}
                      </span>
                    ) : isLevelOnlyLocked ? (
                      <span>
                        <strong style={{ color: 'var(--ant-color-primary, #1677ff)' }}>
                          {t('user_levels.effect_level_only_title', '当前生效效果（强制按本等级 {{rate}}x 计费）：', { rate: formatRate(discountNum) })}
                        </strong>
                        {t('user_levels.effect_level_only_desc', '已忽略模型全站折扣、用户专属模型折扣与上游渠道倍率。哪怕模型自身打折或给用户配置了模型折扣，该等级用户也一律强制按 {{rate}}x 收费（仅受模型最低限价保护）。', { rate: formatRate(discountNum) })}
                      </span>
                    ) : (
                      <span>
                        <strong>{t('user_levels.effect_multi_title', '当前生效效果（多维比价取最低优惠）：')}</strong>
                        {t('user_levels.effect_multi_desc', '系统将在已开启的「{{selected}}」中自动取数值最低（最优惠）的一项计费{{ignored}}；若低于模型折扣限价，则按模型限价兜底。', {
                          selected: DISCOUNT_OPTIONS.filter(o => !o.exclusive && selectedDiscounts.includes(o.value))
                            .map(o => (o.value === 1 ? `${o.label}(${formatRate(discountNum)}x)` : o.label))
                            .join('、'),
                          ignored: selectedDiscounts.length < MULTI_DISCOUNT_VALUES.length
                            ? t('user_levels.effect_ignored_paren', '（已忽略：{{items}}）', {
                                items: DISCOUNT_OPTIONS.filter(o => !o.exclusive && !selectedDiscounts.includes(o.value)).map(o => o.label).join('、'),
                              })
                            : '',
                        })}
                      </span>
                    )}
                  </div>
                )}
              </div>
            </Form.Item>
            <Form.Item 
              name="discount" 
              label={t('user_levels.discount', '计费倍率 (Discount/Multiplier)')} 
              rules={[
                { required: isLevelDiscountSelected, message: t('user_levels.discount_required', '请输入计费倍率') },
                {
                  validator: (_, val) => {
                    if (!isLevelDiscountSelected) return Promise.resolve();
                    if (val === undefined || val === null || Number.isNaN(Number(val)) || Number(val) <= 0) {
                      return Promise.reject(new Error(t('user_levels.discount_gt_zero', '计费倍率必须大于 0')));
                    }
                    return Promise.resolve();
                  },
                },
              ]}
              extra={
                isLevelDiscountSelected ? (
                  t('user_levels.discount_extra_enabled', '设置本等级的计费乘数：1.00 为原价；小于 1 为打折（如 0.80 代表 8 折）；大于 1 为加倍收费（如 2.00 代表 2 倍收费，加价时建议在上方选择「强制仅按本等级倍率」）。')
                ) : (
                  <span style={{ color: 'var(--ant-color-warning)' }}>
                    {isSiteFloorOnly
                      ? t('user_levels.discount_extra_site_floor_prefix', '上方已单选「模型站点折扣限价」，此等级倍率暂不参与计费（')
                      : t('user_levels.discount_extra_disabled_prefix', '上方未勾选「用户等级折扣」，此等级倍率暂不参与计费（')}
                    {canEdit ? (
                      <a
                        onClick={(e) => {
                          e.preventDefault();
                          applyDiscountOptions(
                            isSiteFloorOnly ? [1] : [...selectedDiscounts, 1]
                          );
                        }}
                        style={{ cursor: 'pointer', textDecoration: 'underline' }}
                      >
                        {t('user_levels.click_to_enable_now', '点击此处立即勾选启用')}
                      </a>
                    ) : (
                      <span>{t('admin_perm.readonly_mode', '只读查看')}</span>
                    )}
                    {t('user_levels.discount_extra_disabled_suffix', '）。')}
                  </span>
                )
              }
            >
              <InputNumber disabled={!canEdit || !isLevelDiscountSelected} style={{ width: '100%' }} min={0.001} max={999} step={0.01} precision={3} />
            </Form.Item>
            <Form.Item name="description" label={t('user_levels.description')}>
              <Input.TextArea rows={4} placeholder={t('user_levels.description_placeholder', '描述该组特权或补充信息...')} />
            </Form.Item>
            <Form.Item 
              name="sort_order" 
              label={t('user_levels.sort_order_label', '排序（数字越大越靠前）')} 
              extra={t('user_levels.sort_order_extra', '数字大的将显示在列表前面')}
            >
              <InputNumber style={{ width: '100%' }} />
            </Form.Item>
            <Form.Item 
              name="is_default" 
              label={t('user_levels.is_default_label', '设为默认注册等级')} 
              valuePropName="checked"
              extra={t('user_levels.is_default_extra', '开启后，新用户注册时将自动成为该等级。同一时间只能有一个默认注册等级，设置后会覆盖之前的默认等级。')}
            >
              <Switch />
            </Form.Item>
            <Form.Item
              name="purchasable"
              label={t('user_levels.purchasable_label', '可购买用户等级')}
              valuePropName="checked"
              extra={t('user_levels.purchasable_extra', '开启后，这个等级才会出现在「营销卡券会员 → 会员卡券方案」的会员等级里，可以被选为升级目标。关闭后，新建方案选不到它。')}
            >
              <Switch />
            </Form.Item>
          </TabPane>

          <TabPane tab={t('user_levels.tab_marketing', '等级营销推广')} key="2" forceRender>
            <div className="space-y-2.5 pt-0.5">
              {/* 专属推广模式开关卡片 */}
              <div className="rounded-lg border border-border bg-card px-4 py-3 shadow-sm">
                <div className="flex items-center justify-between gap-4">
                  <div className="space-y-0.5 min-w-0">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="text-[13px] font-semibold text-foreground">{t('user_levels.marketing_mode_title', '专属推广模式')}</span>
                      <span className={`text-[11px] px-2 py-0.5 rounded-full border font-medium transition-colors ${
                        isMarketingActive 
                          ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400' 
                          : 'border-border bg-muted text-muted-foreground'
                      }`}>
                        {isMarketingActive ? t('user_levels.state_on', '已开启') : t('user_levels.state_off', '已关闭')}
                      </span>
                      <span className="text-[11px] px-2 py-0.5 rounded-full border border-border bg-muted/60 text-muted-foreground font-medium">{t('user_levels.high_priority', '高优先级')}</span>
                      {!isAdd && (
                        <span className="text-[11px] text-muted-foreground/70 hidden sm:inline">{t('user_levels.instant_effect_paren', '（切换即时生效）')}</span>
                      )}
                    </div>
                    <p className="text-xs text-muted-foreground m-0 leading-relaxed">
                      {t('user_levels.marketing_mode_desc', '开启后按下方比例发放新返佣、用本等级注册赠送覆盖全局赠礼，并可将受邀注册的新用户直接分配至指定等级。关闭后不再产生新返佣，已入账佣金保留；注册赠送与初始等级回到全局配置。')}
                    </p>
                  </div>
                  <div className="shrink-0 flex items-center">
                    <Form.Item name="marketing_enabled" valuePropName="checked" className="!mb-0">
                      <Switch
                        loading={marketingToggleLoading}
                        onChange={handleMarketingEnabledChange}
                      />
                    </Form.Item>
                  </div>
                </div>
              </div>

              {/* 受开关控制的配置卡片区域 */}
              <div className={`space-y-2.5 transition-all duration-200 ${!isMarketingActive ? 'opacity-60 select-none' : ''}`}>
                {/* 返佣规则卡片 */}
                <div className="rounded-lg border border-border bg-card shadow-sm">
                  <div className="px-4 py-2 border-b border-border/60 flex items-baseline justify-between gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-foreground">{t('user_levels.commission_rules_title', '返佣规则')}</span>
                    <span className="text-xs text-muted-foreground">{t('user_levels.commission_rules_subtitle', '配置邀请人获得的返利比例与结算基准')}</span>
                  </div>
                  <div className="px-4 py-3">
                    <Row gutter={[12, 12]}>
                      <Col xs={24} sm={12}>
                        <Form.Item 
                          name="commission_ratio" 
                          label={t('user_levels.commission_ratio_label', '返利比例 (邀请返现)')} 
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.commission_ratio_required', '请输入返利比例') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            max={1} 
                            step={0.01} 
                            precision={2} 
                            placeholder="0% ~ 100%"
                            formatter={value => `${Math.round((Number(value) || 0) * 100)}%`}
                            parser={value => (parseFloat(value?.replace('%', '') || '0') / 100) as any}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={12}>
                        <Form.Item
                          name="commission_basis"
                          label={t('user_levels.commission_basis_label', '返佣发放基准')}
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.commission_basis_required', '请选择发放基准') }] : []}
                          className="!mb-0"
                        >
                          <Radio.Group 
                            disabled={!marketingEditable}
                            optionType="button" 
                            buttonStyle="solid" 
                            style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', width: '100%' }}
                          >
                            <Radio.Button value="consumption" className="text-center">{t('user_levels.basis_consumption', '按实际消费')}</Radio.Button>
                            <Radio.Button value="recharge" className="text-center">{t('user_levels.basis_recharge', '按充值发放')}</Radio.Button>
                          </Radio.Group>
                        </Form.Item>
                      </Col>
                    </Row>
                    <div className="mt-2 text-[12px] text-muted-foreground/80 flex items-center gap-1.5">
                      <span>💡</span>
                      <span>{t('user_levels.commission_basis_tip', '实际消费按调用净额计入，充值按在线支付到账即时发放。返利直接进入邀请人佣金钱包。')}</span>
                    </div>
                  </div>
                </div>

                {/* 佣金划转限额卡片 */}
                <div className="rounded-lg border border-border bg-card shadow-sm">
                  <div className="px-4 py-2 border-b border-border/60 flex items-baseline justify-between gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-foreground">{t('user_levels.transfer_limit_title', '佣金划转限额')}</span>
                    <span className="text-xs text-muted-foreground">{t('user_levels.transfer_limit_subtitle', '控制佣金钱包划转至系统可用余额的额度门槛')}</span>
                  </div>
                  <div className="px-4 py-3">
                    <Row gutter={[12, 12]}>
                      <Col xs={24} sm={12}>
                        <Form.Item
                          name="commission_transfer_min"
                          label={t('user_levels.transfer_min_label', '最低划转金额')}
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.transfer_min_required', '请输入最低划转金额') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            step={1} 
                            precision={2} 
                            placeholder={t('user_levels.zero_unlimited', '0 为不限制')}
                            suffix={currencyUnit}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={12}>
                        <Form.Item
                          name="commission_transfer_max"
                          label={t('user_levels.transfer_max_label', '单次划转上限')}
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.transfer_max_required', '请输入单次最多划转金额') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            step={1} 
                            precision={2} 
                            placeholder={t('user_levels.zero_unlimited', '0 为不限制')}
                            suffix={currencyUnit}
                          />
                        </Form.Item>
                      </Col>
                    </Row>
                  </div>
                </div>

                {/* 注册赠礼与每日限额卡片 */}
                <div className="rounded-lg border border-border bg-card shadow-sm">
                  <div className="px-4 py-2 border-b border-border/60 flex items-baseline justify-between gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-foreground">{t('user_levels.invite_gift_title', '注册赠礼与每日限额')}</span>
                    <span className="text-xs text-muted-foreground">{t('user_levels.invite_gift_subtitle', '新用户通过邀请注册时的双向额度奖励及每日防刷上限')}</span>
                  </div>
                  <div className="px-4 py-3">
                    <Row gutter={[12, 12]}>
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="invite_reward_inviter" 
                          label={t('user_levels.inviter_reward_label', '邀请人奖励额度')} 
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.inviter_reward_required', '请输入邀请人奖励') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            step={1} 
                            precision={2} 
                            placeholder="0.00"
                            suffix={currencyUnit}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="invite_reward_invitee" 
                          label={t('user_levels.invitee_reward_label', '受邀人新客额度')} 
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.invitee_reward_required', '请输入受邀人奖励') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            step={1} 
                            precision={2} 
                            placeholder="0.00"
                            suffix={currencyUnit}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="daily_invite_limit" 
                          label={t('user_levels.daily_invite_limit_label', '每日奖励名额上限')} 
                          rules={isMarketingActive ? [{ required: true, message: t('user_levels.daily_invite_limit_required', '请输入每日上限') }] : []}
                          className="!mb-0"
                        >
                          <InputNumber 
                            disabled={!marketingEditable}
                            style={{ width: '100%' }} 
                            min={0} 
                            step={1} 
                            precision={0} 
                            placeholder={t('user_levels.zero_no_limit', '0 为无限制')}
                            suffix={t('user_levels.persons_per_day', '人/天')}
                          />
                        </Form.Item>
                      </Col>
                    </Row>
                  </div>
                </div>

                {/* 邀请注册指定用户等级卡片 */}
                <div className="rounded-lg border border-border bg-card shadow-sm">
                  <div className="px-4 py-2 border-b border-border/60 flex items-baseline justify-between gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-foreground">{t('user_levels.invite_target_title', '邀请注册指定用户等级')}</span>
                    <span className="text-xs text-muted-foreground">{t('user_levels.invite_target_subtitle', '通过本等级用户的专属邀请链接注册时，新用户自动分配到指定的用户等级及有效时长')}</span>
                  </div>
                  <div className="px-4 py-3">
                    <Row gutter={[12, 12]}>
                      <Col
                        xs={24}
                        sm={watchedInviteTargetGroupKey && (watchedInviteDurationMode === 'days' || watchedInviteDurationMode === 'hours') ? 10 : 12}
                      >
                        <Form.Item
                          name="invite_target_group_key"
                          label={t('user_levels.invite_target_group_label', '受邀新用户自动分配等级')}
                          className="!mb-0"
                        >
                          <Select
                            disabled={!marketingEditable}
                            showSearch
                            optionLabelProp="label"
                            options={inviteTargetLevelOptions}
                            placeholder={t('user_levels.invite_target_placeholder', '跟随系统默认注册等级（不单独指定）')}
                            filterOption={(input, option) => {
                              const q = input.trim().toLowerCase();
                              if (!q) return true;
                              return String((option as { searchText?: string })?.searchText || '').includes(q);
                            }}
                            optionRender={(option) => {
                              const d = option.data as {
                                titleText?: string;
                                groupKey?: string;
                                rateText?: string;
                                descText?: string;
                                isDefault?: boolean;
                                isCurrent?: boolean;
                              };
                              return (
                                <div className="py-0.5 leading-snug">
                                  <div className="flex items-center justify-between gap-2">
                                    <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                                      <span className="font-medium text-[13px] text-foreground truncate">{d.titleText}</span>
                                      {d.groupKey && (
                                        <span className="text-xs text-muted-foreground">({d.groupKey})</span>
                                      )}
                                      {d.isDefault && (
                                        <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/80 text-muted-foreground leading-4">
                                          {t('user_levels.default_register_tag', '默认注册')}
                                        </span>
                                      )}
                                      {d.isCurrent && (
                                        <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-border bg-muted/80 text-muted-foreground leading-4">
                                          {t('user_levels.current_level_tag', '当前等级')}
                                        </span>
                                      )}
                                    </div>
                                    {d.rateText && (
                                      <span className="shrink-0 inline-flex items-center text-[11px] px-1.5 py-0 rounded border border-border bg-muted/70 text-foreground font-mono font-medium leading-4">
                                        {rateLabel} {d.rateText}
                                      </span>
                                    )}
                                  </div>
                                  <div className="text-[11px] text-muted-foreground truncate mt-0.5">
                                    {t('user_levels.remark_colon_text', '备注：{{text}}', { text: d.descText || t('user_levels.no_remark', '暂无备注') })}
                                  </div>
                                </div>
                              );
                            }}
                          />
                        </Form.Item>
                      </Col>
                      <Col
                        xs={24}
                        sm={watchedInviteTargetGroupKey && (watchedInviteDurationMode === 'days' || watchedInviteDurationMode === 'hours') ? 8 : 12}
                      >
                        <Form.Item
                          name="invite_target_duration_mode"
                          label={t('user_levels.invite_duration_mode_label', '分配等级有效期')}
                          className="!mb-0"
                        >
                          <Radio.Group
                            disabled={!marketingEditable || !watchedInviteTargetGroupKey}
                            optionType="button"
                            buttonStyle="solid"
                            style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', width: '100%' }}
                          >
                            <Radio.Button value="permanent" className="text-center !px-1.5">{t('orders.duration_permanent', '永久有效')}</Radio.Button>
                            <Radio.Button value="days" className="text-center !px-1.5">{t('user_levels.duration_by_days', '按天')}</Radio.Button>
                            <Radio.Button value="hours" className="text-center !px-1.5">{t('user_levels.duration_by_hours', '按小时')}</Radio.Button>
                          </Radio.Group>
                        </Form.Item>
                      </Col>
                      {watchedInviteTargetGroupKey && watchedInviteDurationMode === 'days' && (
                        <Col xs={24} sm={6}>
                          <Form.Item
                            name="invite_target_duration_days"
                            label={t('user_levels.valid_days_label', '有效天数')}
                            rules={isMarketingActive ? [{ required: true, type: 'number', min: 1, message: t('user_levels.valid_days_required', '请输入有效天数') }] : []}
                            className="!mb-0"
                          >
                            <InputNumber
                              disabled={!marketingEditable}
                              style={{ width: '100%' }}
                              min={1}
                              max={36500}
                              step={1}
                              precision={0}
                              suffix={t('common.days', '天')}
                            />
                          </Form.Item>
                        </Col>
                      )}
                      {watchedInviteTargetGroupKey && watchedInviteDurationMode === 'hours' && (
                        <Col xs={24} sm={6}>
                          <Form.Item
                            name="invite_target_duration_hours"
                            label={t('user_levels.valid_hours_label', '有效小时数')}
                            rules={isMarketingActive ? [{ required: true, type: 'number', min: 1, message: t('user_levels.valid_hours_required', '请输入有效小时数') }] : []}
                            className="!mb-0"
                          >
                            <InputNumber
                              disabled={!marketingEditable}
                              style={{ width: '100%' }}
                              min={1}
                              max={876000}
                              step={1}
                              precision={0}
                              suffix={t('user_levels.unit_hours', '小时')}
                            />
                          </Form.Item>
                        </Col>
                      )}
                    </Row>
                    <div className="mt-2 text-[12px] text-muted-foreground/80 flex items-center gap-1.5">
                      <span>💡</span>
                      <span>
                        {!watchedInviteTargetGroupKey
                          ? t('user_levels.invite_target_hint_unset', '开启专属推广模式后生效；未指定时，通过邀请链接注册的新用户将自动分配至系统默认注册等级。')
                          : watchedInviteDurationMode === 'days'
                            ? t('user_levels.invite_target_hint_days', '受邀注册的新用户将自动分配至所选等级，有效期 {{count}} 天；到期后若未变更为其他等级，将自动恢复为系统默认注册等级。', { count: watchedInviteDurationDays || 30 })
                            : watchedInviteDurationMode === 'hours'
                              ? t('user_levels.invite_target_hint_hours', '受邀注册的新用户将自动分配至所选等级，有效期 {{count}} 小时；到期后若未变更为其他等级，将自动恢复为系统默认注册等级。', { count: watchedInviteDurationHours || 24 })
                              : t('user_levels.invite_target_hint_permanent', '受邀注册的新用户将直接永久分配至所选等级。')}
                      </span>
                    </div>
                  </div>
                </div>

                {/* 邀请专属链接注册方式卡片 */}
                <div className="rounded-lg border border-border bg-card shadow-sm">
                  <div className="px-4 py-2 border-b border-border/60 flex items-baseline justify-between gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-foreground">{t('user_levels.invite_reg_methods_title', '邀请专属链接注册方式')}</span>
                    <span className="text-xs text-muted-foreground">{t('user_levels.invite_reg_methods_subtitle', '通过本等级用户的邀请专属注册链接进入注册页时，可单独配置开放用户名、邮箱注册')}</span>
                  </div>
                  <div className="px-4 py-3">
                    <Row gutter={[12, 12]}>
                      <Col xs={24} sm={12}>
                        <div className="rounded-md border border-border/70 bg-muted/20 px-3 py-2.5 flex items-center justify-between gap-3">
                          <div className="min-w-0">
                            <div className="text-[13px] font-medium text-foreground">{t('user_levels.allow_username_reg_title', '支持用户名注册')}</div>
                            <div className="text-[11px] text-muted-foreground mt-0.5 leading-snug">
                              {t('user_levels.allow_username_reg_desc', '通过邀请专属链接进入注册页时，开放站点用户名 + 密码注册')}
                            </div>
                          </div>
                          <Form.Item name="invite_allow_username_reg" valuePropName="checked" className="!mb-0 shrink-0">
                            <Switch disabled={!marketingEditable} />
                          </Form.Item>
                        </div>
                      </Col>
                      <Col xs={24} sm={12}>
                        <div className="rounded-md border border-border/70 bg-muted/20 px-3 py-2.5 flex items-center justify-between gap-3">
                          <div className="min-w-0">
                            <div className="text-[13px] font-medium text-foreground">{t('user_levels.allow_email_reg_title', '支持邮箱注册')}</div>
                            <div className="text-[11px] text-muted-foreground mt-0.5 leading-snug">
                              {t('user_levels.allow_email_reg_desc', '通过邀请专属链接进入注册页时，开放站点邮箱验证码 + 密码注册')}
                            </div>
                          </div>
                          <Form.Item name="invite_allow_email_reg" valuePropName="checked" className="!mb-0 shrink-0">
                            <Switch disabled={!marketingEditable} />
                          </Form.Item>
                        </div>
                      </Col>
                    </Row>
                    <div className="mt-2 text-[12px] text-muted-foreground/80 flex items-start gap-1.5 leading-relaxed">
                      <span className="shrink-0">💡</span>
                      <span>
                        {t('user_levels.invite_reg_security_hint', '即使「基础设置 → 注册设置」中所有注册方式全部关闭，只要通过邀请专属注册链接（如 /register?aff=...）跳转到注册页面，仍可使用此处开启的方式注册；邀请链接注册同样遵循「站点安全」配置（IP 防刷与黑白名单、邮箱域名白名单、同邮箱最大注册数等），且上下级关系确认保持原有规则。')}
                      </span>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </TabPane>

          <TabPane tab={<span><KeyOutlined /> {t('user_levels.tab_keys', '密钥配置')}</span>} key="3" forceRender>
            <Form.Item 
              name="max_token_count" 
              label={t('user_levels.max_token_count_label', '最大密钥创建数量')} 
              rules={[{ required: true }]}
              extra={t('user_levels.max_token_count_extra', '限制该等级用户可以创建的 API 密钥数量上限。设为 0 表示禁止创建密钥。')}
            >
              <InputNumber style={{ width: '100%' }} min={0} max={1000} step={1} precision={0} />
            </Form.Item>
          </TabPane>

          <TabPane tab={t('user_levels.tab_logs', '日志配置')} key="4" forceRender>
            <Form.Item 
              name="allow_view_log_details" 
              label={t('user_levels.allow_view_log_details_label', '查看日志详情')} 
              valuePropName="checked"
              extra={t('user_levels.allow_view_log_details_extra', '设置关闭后，属于当前用户等级的用户在页面的使用日志和任务日志里只能看列表信息，无法点击下拉看详细内容（同时隐藏使用日志的详情文案和任务日志的加号图标），设置开启后才能看。')}
            >
              <Switch />
            </Form.Item>
          </TabPane>

          <TabPane tab={<span><FileTextOutlined /> {t('user_levels.tab_invoices', 'Invoices收据&发票')}</span>} key="5" forceRender>
            <Form.Item 
              name="invoice_enabled" 
              label={t('user_levels.invoice_enabled_label', '开启该用户等级的 Invoices 收据与发票功能')} 
              valuePropName="checked"
              extra={t('user_levels.invoice_enabled_extra', '开启后，属于该等级的用户登录时可在「账户中心 -> 财务发票 (Invoices)」中使用发票与交易凭单功能；关闭则对该等级用户隐藏。')}
            >
              <Switch />
            </Form.Item>

            <Card 
              size="small" 
              style={{ 
                marginTop: 16, 
                borderRadius: 8, 
                background: 'var(--ant-color-bg-container)',
                border: '1px solid var(--ant-color-border-secondary)'
              }}
            >
              <Space direction="vertical" size={12} style={{ width: '100%' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 14, fontWeight: 500 }}>
                  <FileTextOutlined style={{ color: '#722ed1', fontSize: 18 }} />
                  <span>{t('user_levels.invoice_global_card_title', '发票与收据全局业务参数统一配置')}</span>
                </div>
                <div style={{ color: 'var(--ant-color-text-secondary)', fontSize: 13, lineHeight: 1.6 }}>
                  {t('user_levels.invoice_global_card_desc', '发票开票主体、纳税人识别号、销方联系邮箱、国际海外模式（商业发票/收据前缀、货币符号、打印条款）与中国大陆境内增值税发票规则（起开门槛、税率、应税劳务类目）等全局业务参数，已统一移至「支付财务设置 → Invoices收据&发票」中集中维护。在此处开启本等级权限后，该等级用户即可使用全局配置的发票功能。')}
                </div>
                <div style={{ marginTop: 4 }}>
                  <Button 
                    type="primary" 
                    icon={<SettingOutlined />}
                    onClick={() => navigate(`/${adminPath}/payment-settings?tab=invoices`)}
                    style={{
                      backgroundColor: '#722ed1',
                      borderColor: '#722ed1',
                      color: '#ffffff',
                      fontWeight: 500,
                      borderRadius: 6,
                      boxShadow: '0 2px 8px rgba(114, 46, 209, 0.4)',
                    }}
                  >
                    {t('user_levels.goto_payment_settings_invoices', '前往「支付财务设置」配置发票详细规则')}
                  </Button>
                </div>
              </Space>
            </Card>
          </TabPane>

          <TabPane tab={t('user_levels.tab_team', '团队配置')} key="6" forceRender>
            <Form.Item
              name="team_enabled"
              label={t('user_levels.team_enabled_label', '开启团队功能')}
              valuePropName="checked"
              extra={t('user_levels.team_enabled_extra', '关闭后，这个等级的用户不能创建、加入或切换进团队。已经创建团队的人仍可以在团队管理里把余额划回并解散。')}
            >
              <Switch />
            </Form.Item>
            <Form.Item
              name="team_max_owned"
              label={t('user_levels.team_max_owned_label', '默认可创建团队数')}
              rules={[{ required: true, type: 'number', min: 0 }]}
              extra={t('user_levels.team_max_owned_extra', '这个等级的用户默认可创建的团队数量。填 0 表示不能创建。单个用户可以在用户编辑里单独改。')}
            >
              <InputNumber style={{ width: '100%' }} min={0} max={1000} step={1} precision={0} />
            </Form.Item>
            <Form.Item
              name="team_max_joined"
              label={t('user_levels.team_max_joined_label', '默认可加入团队数')}
              rules={[{ required: true, type: 'number', min: 0 }]}
              extra={t('user_levels.team_max_joined_extra', '这个等级的用户默认可加入的团队数量，不含自己创建的团队。填 0 表示不能加入。')}
            >
              <InputNumber style={{ width: '100%' }} min={0} max={1000} step={1} precision={0} />
            </Form.Item>
            <Form.Item
              name="team_max_members"
              label={t('user_levels.team_max_members_label', '默认单团队人数上限（含创建者）')}
              extra={t('user_levels.team_max_members_extra', '单团队可容纳的总人数上限（含创建者本人）。默认 10；留空或填 -1 表示不限人数，填 0 或 1 表示不可邀请其他成员。')}
            >
              <InputNumber
                style={{ width: '100%' }}
                min={-1}
                max={10000}
                step={1}
                precision={0}
                placeholder={t('user_levels.team_max_members_placeholder', '留空或 -1 表示不限')}
              />
            </Form.Item>
          </TabPane>
        </Tabs>
      </Form>
    </Card>
  );
};

export default UserLevelEdit;
