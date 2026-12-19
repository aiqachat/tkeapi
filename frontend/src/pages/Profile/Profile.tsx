/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useCallback, useRef } from 'react';
import { Card, ConfigProvider, Typography, Avatar, Button, Form, Input, message, Select, Grid, Tag, Spin, Alert, DatePicker } from 'antd';
import {
  UserOutlined,
  CameraOutlined,
  IdcardOutlined,
  EyeOutlined,
  SafetyOutlined,
  EditOutlined,
  CloseOutlined,
  SafetyCertificateOutlined,
} from '@ant-design/icons';
import dayjs from 'dayjs';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { Check, ChevronDown } from 'lucide-react';
import request from '../../utils/request';
import type { User, UserKyc, UserKycStatus, UserKycType } from '../../types';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import UserKycFormFields, {
  bothKycToFormValues,
  formValuesToKycPayload,
  type KycFormValues,
} from '../../components/UserKycFormFields';
import UserKycDetailViewer from '../../components/UserKycDetailViewer';
import AvatarCropModal from '../../components/AvatarCropModal';
import PageHeader from '../../components/PageHeader';
import AccountSecuritySection from '../../components/UserSettingsModal/AccountSecuritySection';
import {
  ActionPillButton,
  InlineCollapsePanel,
} from '../../components/UserSettingsModal/inlineSection';
import {
  buildPageInlineCss,
  getDefaultInlinePalette,
  getPageInlineButtonTheme,
  useInlineAccordion,
} from '../../components/UserSettingsModal/inlineSectionUtils';
import { maskDocNumber } from '../../utils/maskDocNumber';

const { Title, Text } = Typography;

function birthYmPayload(value: unknown): string {
  if (dayjs.isDayjs(value)) {
    return value.isValid() ? value.format('YYYY-MM') : '';
  }
  if (typeof value === 'string') return value.trim();
  return '';
}

function formatBirthYm(value: string | undefined, language?: string) {
  if (!value) return value;
  const matched = /^(\d{4})-(\d{2})$/.exec(value);
  if (!matched) return value;
  const lang = (language || '').toLowerCase();
  if (lang.startsWith('zh') || lang.startsWith('ja')) {
    return `${matched[1]}年${matched[2]}月`;
  }
  if (lang.startsWith('ko')) {
    return `${matched[1]}년 ${matched[2]}월`;
  }
  return value;
}

/** 姓在前：中文、日文、韩文、越南文。其余语言名在前、姓在后。 */
const SURNAME_FIRST_LANG = /^(zh|ja|ko|vi)(-|$)/i;

function isCjkNamePart(value: string) {
  return /^[\u3400-\u9fff\uf900-\ufaff\u3040-\u30ff\uac00-\ud7af·・\s]+$/.test(value);
}

function formatProfileName(firstName?: string | null, lastName?: string | null, language?: string) {
  const given = (firstName || '').trim();
  const family = (lastName || '').trim();
  if (!given && !family) return undefined;
  const surnameFirst = SURNAME_FIRST_LANG.test((language || 'zh').replace('_', '-'));
  const parts = (surnameFirst ? [family, given] : [given, family]).filter(Boolean);
  if (parts.length < 2) return parts[0];
  const tight = surnameFirst && parts.every(isCjkNamePart);
  return parts.join(tight ? '' : ' ');
}

const timezoneOptions = (() => {
  const timezones = Intl.supportedValuesOf ? Intl.supportedValuesOf('timeZone') : [
    'Asia/Shanghai', 'Asia/Tokyo', 'America/New_York', 'Europe/London'
  ];
  
  const grouped: Record<string, { value: string, label: string }[]> = {};
  
  timezones.forEach(tz => {
    const parts = tz.split('/');
    if (parts.length >= 2) {
      const group = parts[0];
      const city = parts.slice(1).join('/').replace(/_/g, ' ');
      
      const date = new Date();
      const str = date.toLocaleString('en-US', { timeZone: tz, timeZoneName: 'shortOffset' });
      const match = str.match(/(GMT|UTC)([+-]\d{1,2}(:\d{2})?)/);
      let offset = '';
      if (match) {
        offset = ` (UTC${match[2]})`;
      } else if (str.includes('GMT') || str.includes('UTC')) {
        offset = ' (UTC+0)';
      }
      
      if (!grouped[group]) grouped[group] = [];
      grouped[group].push({ value: tz, label: `${tz.replace(/_/g, ' ')}${offset}` });
    }
  });
  
  return Object.entries(grouped)
    .map(([group, options]) => ({
      label: group,
      options: options.sort((a, b) => a.label.localeCompare(b.label))
    }))
    .sort((a, b) => a.label.localeCompare(b.label));
})();

const formatTimezoneDisplay = (tz: string) => {
  if (!tz) return '';
  const displayTz = tz.replace(/_/g, ' ');
  try {
    const date = new Date();
    const str = date.toLocaleString('en-US', { timeZone: tz, timeZoneName: 'shortOffset' });
    const match = str.match(/(GMT|UTC)([+-]\d{1,2}(:\d{2})?)/);
    if (match) return `${displayTz} (UTC${match[2]})`;
    if (str.includes('GMT') || str.includes('UTC')) return `${displayTz} (UTC+0)`;
  } catch (e) {}
  return displayTz;
};



type BasicEditKey = 'nickname' | 'name' | 'birth_ym' | 'timezone';

function pickPrimaryKyc(list: UserKyc[]): UserKyc | null {
  // 严格优先默认主体；若默认主体仅为未实名草稿且存在已通过实名，则优先展示已通过实名主体
  return (
    list.find((k) => k.is_default && k.status === 'approved') ||
    list.find((k) => k.is_default && k.status !== 'none') ||
    list.find((k) => k.status === 'approved') ||
    list.find((k) => k.is_default) ||
    list[0] ||
    null
  );
}

function pickKycByType(list: UserKyc[], type: 'personal' | 'enterprise'): UserKyc | null {
  const matched = list.filter((k) => k.kyc_type === type);
  if (matched.length === 0) return null;
  return (
    matched.find((k) => k.is_default) ||
    matched.find((k) => k.status === 'approved') ||
    matched[matched.length - 1]
  );
}

const Profile: React.FC = () => {
  const { t, i18n } = useTranslation();
  const location = useLocation();
  const [profile, setProfile] = useState<User | null>(null);
  const [, setLoading] = useState(true);
  const basicAccordion = useInlineAccordion<BasicEditKey>();
  const [basicSaving, setBasicSaving] = useState(false);
  const [kycForm] = Form.useForm();
  const { setUser } = useAuthStore();
  const { settings, fetchSettings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const inlinePalette = getDefaultInlinePalette(isLight);
  const cardBg = inlinePalette.cardBg;
  const cardBorder = `1px solid ${inlinePalette.cardBorder}`;
  const mainText = inlinePalette.textPrimary;
  const subText = inlinePalette.textSecondary;
  const avatarBg = isLight ? '#e8e8e8' : '#303030';
  const avatarBorder = isLight ? '2px solid #d9d9d9' : '2px solid #505050';
  const [avatarFile, setAvatarFile] = useState<File | null>(null);
  const avatarInputRef = useRef<HTMLInputElement | null>(null);
  const { useBreakpoint } = Grid;
  const screens = useBreakpoint();
  const isMobile =
    Object.keys(screens).length > 0
      ? !screens.md
      : typeof window !== 'undefined' && window.innerWidth < 768;

  // 实名认证 KYC 列表与状态（支持个人与企业 2 条记录独立共存，互不覆盖）
  const [kycList, setKycList] = useState<UserKyc[]>([]);
  const [activeKycTab, setActiveKycTab] = useState<'personal' | 'enterprise'>('personal');
  const [modalKycType, setModalKycType] = useState<'personal' | 'enterprise'>('personal');
  const [kycLoading, setKycLoading] = useState(false);
  const [kycView, setKycView] = useState<'summary' | 'detail' | 'form'>('summary');
  const [kycPanelSeq, setKycPanelSeq] = useState(0);
  const [kycInitialValues, setKycInitialValues] = useState<KycFormValues>(() =>
    bothKycToFormValues('personal', null, null),
  );
  const [kycSaving, setKycSaving] = useState(false);
  const [isReKycMode, setIsReKycMode] = useState(false);
  const kycEnabled = settings?.registration?.enable_user_kyc === true;

  const personalKyc = pickKycByType(kycList, 'personal');
  const enterpriseKyc = pickKycByType(kycList, 'enterprise');

  const fetchProfile = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/user/profile') as unknown as Promise<User>);
      setProfile(resp);
      setUser(resp);
    } catch (e) { console.error(e); }
    finally { setLoading(false); }
  }, [setUser]);

  useEffect(() => {
    fetchProfile();
    fetchSettings(true);
  }, [fetchProfile, fetchSettings]);

  // 快捷跳转到个人中心用户安全区时平滑滚动定位到该卡片
  useEffect(() => {
    const shouldScroll =
      location.hash === '#account-security' ||
      Boolean((location.state as { scrollToSecurity?: boolean } | null)?.scrollToSecurity);
    if (!shouldScroll) return;
    const timer = window.setTimeout(() => {
      document.getElementById('account-security')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }, 120);
    return () => window.clearTimeout(timer);
  }, [location.hash, location.state]);

  const handleAvatarPicked = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    if (!file.type.startsWith('image/')) {
      message.error(t('profile.avatar_invalid_type', '头像只支持图片格式'));
      return;
    }
    if (file.size > 50 * 1024 * 1024) {
      message.error(t('profile.avatar_too_large', '图片不能超过 50MB'));
      return;
    }
    setAvatarFile(file);
  };

  const handleAvatarCropped = async (blob: Blob) => {
    try {
      const formData = new FormData();
      formData.append('file', blob, 'avatar.jpg');
      const res = await (request.post('/user/avatar', formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      }) as unknown as Promise<{ avatar: string }>);
      if (profile) {
        const next = { ...profile, avatar: res.avatar };
        setProfile(next);
        setUser(next);
      }
      setAvatarFile(null);
      message.success(t('profile.avatar_updated', '头像已更新'));
    } catch (err) {
      const e = err as { response?: { data?: { error?: { message?: string } } }; message?: string };
      message.error(e?.response?.data?.error?.message || e?.message || t('profile.avatar_upload_failed', '头像上传失败'));
    }
  };

  const fetchKyc = useCallback(async () => {
    setKycLoading(true);
    try {
      const resp = await (request.get('/user/kyc/list') as unknown as Promise<UserKyc[]>);
      const list = Array.isArray(resp) ? resp : [];
      setKycList(list);
      // 严格以默认/已实名主体为准进行同步
      const defaultItem = pickPrimaryKyc(list);
      const targetType = (defaultItem?.kyc_type as 'personal' | 'enterprise') || 'personal';
      setActiveKycTab(targetType);
    } catch (e) {
      console.error(e);
      setKycList([]);
    } finally {
      setKycLoading(false);
    }
  }, []);

  useEffect(() => {
    fetchKyc();
  }, [fetchKyc]);

  const closeKycPanel = () => {
    if (kycSaving) return;
    setKycView('summary');
    setIsReKycMode(false);
  };

  const openKycDetail = (type?: 'personal' | 'enterprise') => {
    if (kycSaving) return;
    const defaultItem = pickPrimaryKyc(kycList);
    const targetType = type || (defaultItem?.kyc_type as 'personal' | 'enterprise') || activeKycTab;
    setModalKycType(targetType);
    setIsReKycMode(false);
    setKycPanelSeq((s) => s + 1);
    setKycView('detail');
  };

  const openKycForm = (type?: 'personal' | 'enterprise', reKyc = false) => {
    if (kycSaving) return;
    const defaultItem = pickPrimaryKyc(kycList);
    const targetType = type || (defaultItem?.kyc_type as 'personal' | 'enterprise') || activeKycTab;
    setModalKycType(targetType);
    setIsReKycMode(reKyc);
    setKycInitialValues(bothKycToFormValues(targetType, personalKyc, enterpriseKyc));
    setKycPanelSeq((s) => s + 1);
    setKycView('form');
  };

  const handleModalTypeChange = (newType: UserKycType) => {
    setModalKycType(newType);
    const target = newType === 'enterprise' ? enterpriseKyc : personalKyc;
    kycForm.setFieldsValue({
      validity_type: (target?.validity_type as any) || 'long_term',
      expire_at: target?.expire_at ? dayjs(target.expire_at) : null,
      is_default: true,
    });
  };

  const handleSubmitKyc = async () => {
    try {
      const validatedValues = await kycForm.validateFields();
      setKycSaving(true);
      const allFormValues = { ...kycForm.getFieldsValue(true), ...validatedValues };
      // 用户端选择编辑并提交的主体，自动成为生效主体
      allFormValues.is_default = true;
      const payload = formValuesToKycPayload(allFormValues, false);
      await request.put('/user/kyc', payload);
      message.success(
        kycEnabled
          ? (isReKycMode ? t('profile.kyc_rekyc_submitted_toast') : t('profile.kyc_submitted_toast'))
          : t('profile.edit_success')
      );
      setKycView('summary');
      setIsReKycMode(false);
      const savedType = (allFormValues.kyc_type as 'personal' | 'enterprise') || modalKycType;
      setActiveKycTab(savedType);
      await fetchKyc();
    } catch (e: any) {
      if (e?.errorFields) return;
      message.error(e?.message || (kycEnabled ? t('profile.kyc_save_failed') : t('profile.edit_failed')));
      console.error(e);
    } finally {
      setKycSaving(false);
    }
  };

  const toggleBasicPanel = (key: BasicEditKey) => {
    if (basicSaving) return;
    basicAccordion.activate(basicAccordion.activeKey === key ? null : key);
  };

  const handleUpdateBasic = async (fieldKey: BasicEditKey, values: Record<string, unknown>) => {
    setBasicSaving(true);
    try {
      const payload = { ...values };
      if (typeof payload.nickname === 'string') {
        payload.nickname = payload.nickname.trim();
      }
      if (fieldKey === 'birth_ym') {
        payload.birth_ym = birthYmPayload(payload.birth_ym);
      }
      await request.put('/user/profile', payload);
      message.success(t('profile.edit_success'));
      basicAccordion.activate(null);
      await fetchProfile();
    } catch (e) { console.error(e); }
    finally { setBasicSaving(false); }
  };

  const basicInfoItems: Array<{
    key: 'username' | BasicEditKey;
    label: string;
    value?: string | null;
  }> = [
    { key: 'username', label: t('profile.account'), value: profile?.username },
    { key: 'nickname', label: t('profile.nickname'), value: profile?.nickname },
    {
      key: 'name',
      label: t('profile.name'),
      value: formatProfileName(profile?.first_name, profile?.last_name, i18n.language),
    },
    { key: 'birth_ym', label: t('profile.birth_ym'), value: formatBirthYm(profile?.birth_ym, i18n.language) },
    { key: 'timezone', label: t('profile.timezone'), value: formatTimezoneDisplay(profile?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || 'Asia/Shanghai') },
  ];

  const getBasicPanelTitle = (key: BasicEditKey) => {
    if (key === 'nickname') return t('profile.modify_nickname');
    if (key === 'name') return t('profile.modify_name');
    if (key === 'birth_ym') return t('profile.modify_birth_ym');
    return t('profile.modify_timezone');
  };

  const getBasicInitialValues = (key: BasicEditKey) => {
    if (key === 'nickname') return { nickname: profile?.nickname || '' };
    if (key === 'name') return { first_name: profile?.first_name || '', last_name: profile?.last_name || '' };
    if (key === 'birth_ym') return { birth_ym: profile?.birth_ym ? dayjs(profile.birth_ym) : null };
    return { timezone: profile?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || 'Asia/Shanghai' };
  };

  // 基本信息内联编辑表单内容
  const renderBasicPanelContent = (key: BasicEditKey) => {
    switch (key) {
      case 'nickname':
        return (
          <Form.Item
            name="nickname"
            label={t('profile.nickname')}
            rules={[
              { required: true, whitespace: true, message: t('profile.nickname_required', '昵称不能为空') },
              {
                validator: (_, val) => {
                  const trimmed = typeof val === 'string' ? val.trim() : '';
                  if (!trimmed) return Promise.resolve();
                  const len = Array.from(trimmed).length;
                  if (len < 4) {
                    return Promise.reject(new Error(t('profile.nickname_min_length', '昵称长度不能少于 4 个字符')));
                  }
                  if (len > 30) {
                    return Promise.reject(new Error(t('profile.nickname_max_length', '昵称长度最多不能超过 30 个字符')));
                  }
                  if (!/^[\p{L}\p{M}\p{N}_&-]+$/u.test(trimmed) || /^\p{M}|\p{M}{4,}/u.test(trimmed)) {
                    return Promise.reject(new Error(t('profile.nickname_invalid_chars', '昵称仅支持各国语言文字、数字及英文符号 - _ &，不能包含其他标点或特殊字符')));
                  }
                  if (!/[\p{L}\p{N}]/u.test(trimmed)) {
                    return Promise.reject(new Error(t('profile.nickname_not_pure_symbols', '昵称不能全为符号，须包含文字或数字')));
                  }
                  return Promise.resolve();
                },
              },
            ]}
          >
            <Input placeholder={t('profile.nickname')} maxLength={30} />
          </Form.Item>
        );
      case 'name':
        return (
          <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 12 }}>
            <Form.Item
              name="first_name"
              label={t('profile.first_name', '名')}
              rules={[{ max: 32, message: t('profile.first_name_max', '名长度最多不能超过 32 个字符') }]}
            >
              <Input placeholder={t('profile.first_name', '名')} allowClear />
            </Form.Item>
            <Form.Item
              name="last_name"
              label={t('profile.last_name', '姓氏')}
              rules={[{ max: 32, message: t('profile.last_name_max', '姓氏长度最多不能超过 32 个字符') }]}
            >
              <Input placeholder={t('profile.last_name', '姓氏')} allowClear />
            </Form.Item>
          </div>
        );
      case 'birth_ym':
        return (
          <Form.Item name="birth_ym" label={t('profile.birth_ym', '出生年月')}>
            <DatePicker
              picker="month"
              style={{ width: '100%' }}
              placeholder={t('profile.birth_ym_placeholder', '选择出生年月')}
              disabledDate={(current) => !!current && (current.isAfter(dayjs(), 'month') || current.year() < 1900)}
            />
          </Form.Item>
        );
      case 'timezone':
        return (
          <Form.Item name="timezone" label={t('profile.timezone', '时区')} rules={[{ required: true }]}>
            <Select 
              showSearch 
              placeholder={t('profile.select_timezone', '请选择时区')} 
              options={timezoneOptions} 
              filterOption={(input, option: any) =>
                (option?.label as string ?? '').toLowerCase().includes(input.toLowerCase()) ||
                (option?.value as string ?? '').toLowerCase().includes(input.toLowerCase())
              }
            />
          </Form.Item>
        );
    }
  };

  return (
    <div style={{ maxWidth: 1200, margin: '0 auto', padding: screens.md ? '10px 0 32px 0' : '8px 0 20px 0' }}>
      {/* Header Area */}
      <PageHeader
        title={t('menu.profile')}
        description={t('profile.page_desc')}
        marginBottom={14}
      />
      {/* Profile Header */}
      <Card style={{ marginBottom: 8, borderRadius: 8, background: cardBg, border: cardBorder }}
        styles={{ body: { padding: screens.sm ? '28px 32px' : '20px 16px' } }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: screens.sm ? 24 : 16 }}>
          <div style={{ position: 'relative', flexShrink: 0 }}>
            <Avatar size={screens.sm ? 80 : 64} src={profile?.avatar || undefined} icon={<UserOutlined style={{ color: isLight ? '#71717a' : '#a1a1aa' }} />}
              onClick={() => avatarInputRef.current?.click()}
              style={{ background: avatarBg, border: avatarBorder, cursor: 'pointer' }} />
            <Button shape="circle" size="small" icon={<CameraOutlined style={{ fontSize: 10 }} />}
              aria-label={t('profile.avatar_change', '更换头像')}
              onClick={() => avatarInputRef.current?.click()}
              style={{ position: 'absolute', bottom: 0, right: 0, background: isLight ? '#18181b' : '#fafafa', border: 'none', color: isLight ? '#fafafa' : '#18181b' }} />
            <input ref={avatarInputRef} type="file" accept="image/*" hidden onChange={handleAvatarPicked} />
          </div>
          {avatarFile && (
            <AvatarCropModal file={avatarFile} onCancel={() => setAvatarFile(null)} onConfirm={handleAvatarCropped} />
          )}
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '6px 10px', marginBottom: 6 }}>
              <Title
                level={3}
                style={{
                  margin: 0,
                  color: mainText,
                  fontSize: screens.sm ? 24 : 'clamp(17px, 4.6vw, 20px)',
                  lineHeight: 1.3,
                  overflowWrap: 'break-word',
                  maxWidth: '100%',
                }}
              >
                {profile?.nickname || profile?.username || t('profile.nickname')}
              </Title>
              {(profile?.level_name || profile?.user_group) && (
                <div style={{
                  padding: screens.sm ? '2px 10px' : '2px 8px',
                  background: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)',
                  borderRadius: '12px',
                  color: isLight ? '#4b5563' : '#e5e5e5',
                  border: isLight ? '1px solid rgba(0,0,0,0.1)' : '1px solid rgba(255,255,255,0.2)',
                  fontSize: '12px',
                  fontWeight: 600,
                  lineHeight: '18px',
                  whiteSpace: 'nowrap',
                  flexShrink: 0,
                }}>
                  {profile?.level_name || (profile?.user_group === 'default' ? t('profile.membership_default') : profile?.user_group)}
                </div>
              )}
            </div>
            <Text type="secondary" style={{ color: subText, fontSize: screens.sm ? 14 : 13 }}>UID: {profile?.uid}</Text>
          </div>
        </div>
      </Card>

      <ConfigProvider
        button={{ autoInsertSpace: false }}
        select={{
          classNames: { popup: { root: 'usm-select-dropdown' } },
          menuItemSelectedIcon: <Check size={14} strokeWidth={2.1} />,
          suffixIcon: <ChevronDown size={14} style={{ color: subText }} />,
        }}
        theme={getPageInlineButtonTheme(inlinePalette, isLight, isMobile)}
      >
        <div className={`usm-page-security${isMobile ? ' is-mobile' : ''}`}>
          <style>{buildPageInlineCss(inlinePalette, isLight)}</style>

          {/* Basic Info */}
          <Card
            style={{ marginBottom: 8, borderRadius: 8, background: cardBg, border: cardBorder, overflow: 'hidden' }}
            styles={{ body: { padding: 0 } }}
            title={
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <UserOutlined style={{ color: mainText }} />
                <span style={{ fontWeight: 600, color: mainText }}>{t('profile.basic_info', '基本信息')}</span>
              </div>
            }
          >
            {basicInfoItems.map((item, index) => {
              const editKey = item.key === 'username' ? null : item.key;
              const isOpen = editKey !== null && basicAccordion.activeKey === editKey;
              return (
                <div
                  key={item.key}
                  id={`security-item-${item.key}`}
                  style={{
                    borderTop: index > 0 ? `1px solid ${inlinePalette.rowDivider}` : undefined,
                  }}
                >
                  <div
                    className="hover:bg-zinc-100/30 dark:hover:bg-zinc-800/30 transition-all duration-200"
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: isMobile ? 12 : 16,
                      padding: isMobile ? '14px 16px' : '15px 24px',
                      minHeight: 54,
                    }}
                  >
                    <div style={{ width: isMobile ? 96 : 120, flexShrink: 0 }}>
                      <Text style={{ color: subText }}>{item.label}</Text>
                    </div>
                    <div style={{ flex: 1, minWidth: 0, wordBreak: 'break-word' }}>
                      <Text style={{ color: mainText }}>{item.value || t('profile.not_set')}</Text>
                    </div>
                    {editKey && (
                      <div style={{ flexShrink: 0 }}>
                        <ActionPillButton
                          active={isOpen}
                          disabled={basicSaving}
                          icon={isOpen ? <CloseOutlined style={{ fontSize: 12 }} /> : <EditOutlined style={{ fontSize: 12.5 }} />}
                          label={isOpen ? t('common.cancel', '取消') : t('profile.edit', '修改')}
                          onClick={() => toggleBasicPanel(editKey)}
                        />
                      </div>
                    )}
                  </div>
                  {editKey && (
                    <InlineCollapsePanel
                      open={isOpen}
                      mounted={Boolean(basicAccordion.mounted[editKey])}
                      isLight={isLight}
                      isMobile={isMobile}
                      dividerColor={inlinePalette.rowDivider}
                      contentKey={`${editKey}-${basicAccordion.seq[editKey] ?? 0}`}
                    >
                      <div className="usm-inline-form">
                        <div
                          style={{
                            fontSize: 13.5,
                            fontWeight: 600,
                            color: mainText,
                            marginBottom: 12,
                          }}
                        >
                          {getBasicPanelTitle(editKey)}
                        </div>
                        <Form
                          key={`basic-${editKey}-${basicAccordion.seq[editKey] ?? 0}`}
                          layout="vertical"
                          initialValues={getBasicInitialValues(editKey)}
                          onFinish={(values) => void handleUpdateBasic(editKey, values)}
                        >
                          {renderBasicPanelContent(editKey)}
                          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 4 }}>
                            <Button
                              onClick={() => !basicSaving && basicAccordion.activate(null)}
                              disabled={basicSaving}
                            >
                              {t('common.cancel', '取消')}
                            </Button>
                            <Button type="primary" htmlType="submit" loading={basicSaving}>
                              {t('common.save', '保存')}
                            </Button>
                          </div>
                        </Form>
                      </div>
                    </InlineCollapsePanel>
                  )}
                </div>
              );
            })}
          </Card>

          {/* 用户详细 */}
          {(() => {
            // 严格以默认主体为准（管理后台切换默认实名信息时，客户端完全随默认主体同步）
            const defaultItem = pickPrimaryKyc(kycList);
            const currentType = (defaultItem?.kyc_type as 'personal' | 'enterprise') || activeKycTab;
            const isEnterprise = currentType === 'enterprise';
            const activeKyc = defaultItem || (isEnterprise ? enterpriseKyc : personalKyc);
            const activeStatus = (activeKyc?.status as UserKycStatus) || 'none';
            // 即使站点关闭自主实名，管理员手动审核通过的实名主体也展示为已实名状态
            const isApproved = activeStatus === 'approved';
            const kycDetailTarget =
              (modalKycType === currentType ? activeKyc : null) ||
              (modalKycType === 'enterprise' ? enterpriseKyc : personalKyc) ||
              defaultItem;
            const kycPanelOpen = kycView === 'form' || (kycView === 'detail' && Boolean(kycDetailTarget));
            const modalActiveKyc = modalKycType === 'enterprise' ? enterpriseKyc : personalKyc;
            const isModalFormReadOnly = modalActiveKyc?.status === 'approved' && !isReKycMode;

            let tagColor = 'default';
            let tagLabel = t('profile.kyc_status_none');

            if (activeStatus === 'approved') {
              tagColor = 'success';
              tagLabel = isEnterprise ? t('profile.kyc_tag_enterprise_verified') : t('profile.kyc_tag_personal_verified');
            } else if (activeStatus === 'pending') {
              tagColor = 'processing';
              tagLabel = t('profile.kyc_tag_under_review');
            } else if (activeStatus === 'rejected') {
              tagColor = 'error';
              tagLabel = t('profile.kyc_status_rejected');
            } else if (activeStatus === 'expired') {
              tagColor = 'warning';
              tagLabel = t('profile.kyc_status_expired');
            }

            const items = isEnterprise ? [
              { key: 'company_name', label: t('profile.kyc_company_name_label'), value: activeKyc?.company_name },
              { key: 'company_doc_number', label: t('profile.kyc_company_tax_id_short_label'), value: maskDocNumber(activeKyc?.company_doc_number) },
              { key: 'company_email', label: t('profile.kyc_company_email_label'), value: activeKyc?.company_email },
              { key: 'company_phone', label: t('users.kyc_company_phone_label'), value: activeKyc?.company_phone },
            ] : [
              { key: 'real_name', label: t('profile.kyc_real_name_label'), value: activeKyc?.real_name },
              { key: 'id_doc_number', label: t('profile.kyc_id_number_label'), value: maskDocNumber(activeKyc?.id_doc_number) },
              { key: 'personal_email', label: t('profile.kyc_personal_email_label'), value: activeKyc?.personal_email },
              { key: 'personal_phone', label: t('profile.kyc_personal_phone_label'), value: activeKyc?.personal_phone },
            ];

            return (
              <Card
                style={{ marginBottom: 8, borderRadius: 8, background: cardBg, border: cardBorder, overflow: 'hidden' }}
                styles={{ body: { padding: 0 } }}
                title={
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                    <IdcardOutlined style={{ color: mainText }} />
                    <span style={{ fontWeight: 600, color: mainText }}>{t('profile.user_details_card_title')}</span>
                    {kycLoading ? (
                      <Spin size="small" />
                    ) : (kycEnabled || isApproved) ? (
                      <Tag color={tagColor}>
                        {tagLabel}
                      </Tag>
                    ) : null}
                  </div>
                }
                extra={
                  <ActionPillButton
                    active={kycPanelOpen}
                    disabled={kycSaving}
                    icon={
                      kycPanelOpen ? (
                        <CloseOutlined style={{ fontSize: 12 }} />
                      ) : isApproved ? (
                        <EyeOutlined style={{ fontSize: 12.5 }} />
                      ) : kycEnabled ? (
                        <SafetyCertificateOutlined style={{ fontSize: 12.5 }} />
                      ) : (
                        <EditOutlined style={{ fontSize: 12.5 }} />
                      )
                    }
                    label={
                      kycPanelOpen
                        ? (kycView === 'detail' ? t('common.close', '关闭') : t('common.cancel', '取消'))
                        : isApproved
                          ? t('common.view')
                          : (kycEnabled ? t('profile.kyc_verify_btn') : t('profile.kyc_complete_info_btn'))
                    }
                    onClick={() => {
                      if (kycPanelOpen) {
                        closeKycPanel();
                      } else if (isApproved) {
                        openKycDetail(isEnterprise ? 'enterprise' : 'personal');
                      } else {
                        openKycForm(isEnterprise ? 'enterprise' : 'personal', false);
                      }
                    }}
                  />
                }
              >
                {/* 卡片内单视图互斥切换：展开详情或实名表单时替换基础摘要，避免字段重复与上下顺序倒置 */}
                {kycPanelOpen ? (
                  <div
                    key={`kyc-${kycView}-${kycPanelSeq}`}
                    style={{
                      padding: kycView === 'detail' ? 0 : (isMobile ? '16px' : '20px 24px'),
                      animation: 'usmSharedSubPanelEnter 0.22s cubic-bezier(0.22, 1, 0.36, 1)',
                    }}
                  >
                    {kycView === 'detail' ? (
                      <UserKycDetailViewer
                        inline
                        isMobile={isMobile}
                        open={kycPanelOpen}
                        onClose={closeKycPanel}
                        onReKyc={kycEnabled ? () => openKycForm(modalKycType, true) : undefined}
                        kyc={kycDetailTarget}
                      />
                    ) : (
                      <div className="usm-inline-form" style={{ maxWidth: 760 }}>
                        <div
                          style={{
                            marginBottom: 12,
                            fontSize: 13.5,
                            fontWeight: 600,
                            color: mainText,
                          }}
                        >
                          {kycEnabled
                            ? (isReKycMode ? t('profile.kyc_reverify_modal_title') : t('profile.kyc_verify_modal_title'))
                            : t('profile.info_complete_modal_title')}
                        </div>
                        <Form
                          key={`kyc-form-${kycPanelSeq}`}
                          form={kycForm}
                          layout="vertical"
                          initialValues={kycInitialValues}
                        >
                          <UserKycFormFields
                            form={kycForm}
                            mode="user"
                            readOnly={false}
                            currentStatus={modalKycType === 'enterprise' ? (enterpriseKyc?.status as UserKycStatus) : (personalKyc?.status as UserKycStatus)}
                            kycEnabled={kycEnabled}
                            personalKyc={personalKyc}
                            enterpriseKyc={enterpriseKyc}
                            onKycTypeChange={handleModalTypeChange}
                            isReKyc={isReKycMode}
                            hideTypeRadio={false}
                          />
                        </Form>
                        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 8 }}>
                          <Button onClick={closeKycPanel} disabled={kycSaving}>
                            {t('common.cancel')}
                          </Button>
                          {!isModalFormReadOnly && (
                            <Button type="primary" loading={kycSaving} onClick={handleSubmitKyc}>
                              {kycEnabled
                                ? (isReKycMode ? t('profile.kyc_submit_reverify_btn') : t('profile.kyc_submit_verify_btn'))
                                : t('common.save')}
                            </Button>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                ) : (
                  <>
                    {/* 驳回状态提示 */}
                    {kycEnabled && activeStatus === 'rejected' && (
                      <div style={{ padding: isMobile ? '14px 16px 0' : '16px 24px 0' }}>
                        <Alert
                          type="error"
                          showIcon
                          message={isEnterprise ? t('profile.kyc_enterprise_rejected_title') : t('profile.kyc_personal_rejected_title')}
                          description={activeKyc?.reject_reason || t('profile.kyc_rejected_default_desc')}
                        />
                      </div>
                    )}

                    <Spin spinning={kycLoading}>
                      {items.map((item, index) => (
                        <div
                          key={item.key}
                          className="hover:bg-zinc-100/30 dark:hover:bg-zinc-800/30 transition-all duration-200"
                          style={{
                            borderTop: index > 0 ? `1px solid ${inlinePalette.rowDivider}` : undefined,
                            display: 'flex',
                            alignItems: 'center',
                            gap: isMobile ? 12 : 16,
                            padding: isMobile ? '14px 16px' : '15px 24px',
                            minHeight: 54,
                          }}
                        >
                          <div style={{ width: isMobile ? 108 : 140, flexShrink: 0 }}>
                            <Text style={{ color: subText }}>{item.label}</Text>
                          </div>
                          <div style={{ flex: 1, minWidth: 0, wordBreak: 'break-word' }}>
                            <Text style={{ color: mainText }}>{item.value || t('profile.not_set')}</Text>
                          </div>
                        </div>
                      ))}
                    </Spin>
                  </>
                )}
              </Card>
            );
          })()}
        </div>
      </ConfigProvider>

      {/* 用户安全（与设置 -> 用户安全同源复用） */}
      <Card
        id="account-security"
        style={{ borderRadius: 8, background: cardBg, border: cardBorder, overflow: 'hidden', scrollMarginTop: 16 }}
        styles={{ body: { padding: 0 } }}
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <SafetyOutlined style={{ color: mainText }} />
            <span style={{ fontWeight: 600, color: mainText }}>
              {t('user_settings_modal.tab_account', '用户安全')}
            </span>
          </div>
        }
      >
        <AccountSecuritySection
          mode="page"
          isMobile={isMobile}
          onProfileUpdated={setProfile}
        />
      </Card>
    </div>
  );
};

export default Profile;
