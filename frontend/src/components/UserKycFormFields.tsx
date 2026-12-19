/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import {
  Form, Input, Radio, Select, Upload, Button, Space, Typography, Tag, DatePicker, Image, message, Divider, Switch, Modal, Spin,
} from 'antd';
import { UploadOutlined, DeleteOutlined, FilePdfOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import dayjs, { type Dayjs } from 'dayjs';
import i18n from '../i18n';
import request, { adminRequest } from '../utils/request';
import { useThemeStore } from '../store/theme';
import { getDefaultInlinePalette } from './UserSettingsModal/inlineSectionUtils';
import type { UserKyc, UserKycStatus, UserKycType, KycIdDocType, KycCompanyDocType, KycValidityType } from '../types';

const { Text } = Typography;

export const KYC_STATUS_META: Record<UserKycStatus, { label: string; color: string }> = {
  none: { get label() { return i18n.t('profile.kyc_status_none', '未实名'); }, color: 'default' },
  pending: { get label() { return i18n.t('profile.kyc_status_pending', '待审核'); }, color: 'processing' },
  approved: { get label() { return i18n.t('profile.kyc_status_approved', '已实名'); }, color: 'success' },
  rejected: { get label() { return i18n.t('profile.kyc_status_rejected', '已驳回'); }, color: 'error' },
  expired: { get label() { return i18n.t('profile.kyc_status_expired', '已过期'); }, color: 'warning' },
};

export const ID_DOC_OPTIONS: { value: KycIdDocType; label: string }[] = [
  { value: 'id_card', get label() { return i18n.t('profile.kyc_doc_id_card', '身份证'); } },
  { value: 'passport', get label() { return i18n.t('profile.kyc_doc_passport', '护照'); } },
  { value: 'driver_license', get label() { return i18n.t('profile.kyc_doc_driver_license', '驾驶证'); } },
  { value: 'other', get label() { return i18n.t('profile.kyc_doc_other', '其他证件'); } },
];

export const COMPANY_DOC_OPTIONS: { value: KycCompanyDocType; label: string }[] = [
  { value: 'unified_social_credit_code', get label() { return i18n.t('profile.kyc_company_doc_credit_code', '营业执照'); } },
  { value: 'other', get label() { return i18n.t('profile.kyc_company_doc_other', '其它企业证件'); } },
];

export type KycFormValues = {
  kyc_type: UserKycType;
  status?: UserKycStatus;
  // 个人用户
  real_name?: string;
  id_doc_type?: KycIdDocType;
  id_doc_number?: string;
  personal_email?: string;
  personal_phone?: string;
  id_doc_front_url?: string;
  id_doc_back_url?: string;
  // 企业用户
  company_name?: string;
  company_doc_type?: KycCompanyDocType;
  company_doc_number?: string;
  company_email?: string;
  company_phone?: string;
  business_license_url?: string;
  tax_registration_url?: string;
  legal_notarization_url?: string;
  // 有效期与审核
  validity_type: KycValidityType;
  expire_at?: Dayjs | null;
  reject_reason?: string;
  admin_remark?: string;
  is_default?: boolean;
};

export function kycToFormValues(kyc?: UserKyc | null): KycFormValues {
  return {
    kyc_type: (kyc?.kyc_type as UserKycType) || 'personal',
    status: (kyc?.status as UserKycStatus) || 'none',
    real_name: kyc?.real_name || undefined,
    id_doc_type: (kyc?.id_doc_type as KycIdDocType) || 'id_card',
    id_doc_number: kyc?.id_doc_number || undefined,
    personal_email: kyc?.personal_email || undefined,
    personal_phone: kyc?.personal_phone || undefined,
    id_doc_front_url: kyc?.id_doc_front_url || undefined,
    id_doc_back_url: kyc?.id_doc_back_url || undefined,
    company_name: kyc?.company_name || undefined,
    company_doc_type: (kyc?.company_doc_type as KycCompanyDocType) || 'unified_social_credit_code',
    company_doc_number: kyc?.company_doc_number || undefined,
    company_email: kyc?.company_email || undefined,
    company_phone: kyc?.company_phone || undefined,
    business_license_url: kyc?.business_license_url || undefined,
    tax_registration_url: kyc?.tax_registration_url || undefined,
    legal_notarization_url: kyc?.legal_notarization_url || undefined,
    validity_type: (kyc?.validity_type as KycValidityType) || 'long_term',
    expire_at: kyc?.expire_at ? dayjs(kyc.expire_at) : null,
    reject_reason: kyc?.reject_reason || undefined,
    admin_remark: kyc?.admin_remark || undefined,
    is_default: kyc?.is_default ?? false,
  };
}

/**
 * 同时装填已有的个人与企业实名数据，支持在表单内无损切换类型且不覆盖已存内容
 */
export function bothKycToFormValues(
  activeType: UserKycType,
  personalKyc?: UserKyc | null,
  enterpriseKyc?: UserKyc | null,
): KycFormValues {
  const activeKyc = activeType === 'enterprise' ? enterpriseKyc : personalKyc;
  return {
    kyc_type: activeType,
    status: (activeKyc?.status as UserKycStatus) || 'none',
    // 个人实名数据
    real_name: personalKyc?.real_name || undefined,
    id_doc_type: (personalKyc?.id_doc_type as KycIdDocType) || 'id_card',
    id_doc_number: personalKyc?.id_doc_number || undefined,
    personal_email: personalKyc?.personal_email || undefined,
    personal_phone: personalKyc?.personal_phone || undefined,
    id_doc_front_url: personalKyc?.id_doc_front_url || undefined,
    id_doc_back_url: personalKyc?.id_doc_back_url || undefined,
    // 企业实名数据
    company_name: enterpriseKyc?.company_name || undefined,
    company_doc_type: (enterpriseKyc?.company_doc_type as KycCompanyDocType) || 'unified_social_credit_code',
    company_doc_number: enterpriseKyc?.company_doc_number || undefined,
    company_email: enterpriseKyc?.company_email || undefined,
    company_phone: enterpriseKyc?.company_phone || undefined,
    business_license_url: enterpriseKyc?.business_license_url || undefined,
    tax_registration_url: enterpriseKyc?.tax_registration_url || undefined,
    legal_notarization_url: enterpriseKyc?.legal_notarization_url || undefined,
    // 当前激活类型的有效期与审核说明
    validity_type: (activeKyc?.validity_type as KycValidityType) || 'long_term',
    expire_at: activeKyc?.expire_at ? dayjs(activeKyc.expire_at) : null,
    reject_reason: activeKyc?.reject_reason || undefined,
    admin_remark: activeKyc?.admin_remark || undefined,
    is_default: activeKyc ? !!activeKyc.is_default : (!personalKyc && !enterpriseKyc),
  };
}

export function formValuesToKycPayload(values: KycFormValues, includeStatus: boolean) {
  const payload: Record<string, unknown> = {
    kyc_type: values.kyc_type,
    real_name: values.real_name || '',
    id_doc_type: values.id_doc_type || '',
    id_doc_number: values.id_doc_number || '',
    personal_email: values.personal_email || '',
    personal_phone: values.personal_phone || '',
    id_doc_front_url: values.id_doc_front_url || '',
    id_doc_back_url: values.id_doc_back_url || '',
    company_name: values.company_name || '',
    company_doc_type: values.company_doc_type || '',
    company_doc_number: values.company_doc_number || '',
    company_email: values.company_email || '',
    company_phone: values.company_phone || '',
    business_license_url: values.business_license_url || '',
    tax_registration_url: values.tax_registration_url || '',
    legal_notarization_url: values.legal_notarization_url || '',
    validity_type: values.validity_type || 'long_term',
    expire_at: values.validity_type === 'expire_date' && values.expire_at
      ? values.expire_at.endOf('day').toISOString()
      : '',
    reject_reason: values.reject_reason || '',
    admin_remark: values.admin_remark || '',
  };
  if (values.is_default !== undefined) {
    payload.is_default = values.is_default;
  }
  if (includeStatus && values.status) {
    payload.status = values.status;
  }
  return payload;
}

const KYC_DOC_MAX_BYTES = 5 * 1024 * 1024;

function isAllowedKycDoc(file: File): boolean {
  const ext = (file.name.split('.').pop() || '').toLowerCase();
  const mime = (file.type || '').toLowerCase();
  const mimeOk = (allowed: string[]) => mime === '' || allowed.includes(mime);
  if (ext === 'jpg' || ext === 'jpeg') return mimeOk(['image/jpeg', 'image/jpg', 'image/pjpeg']);
  if (ext === 'png') return mimeOk(['image/png']);
  if (ext === 'pdf') return mimeOk(['application/pdf', 'application/x-pdf']);
  return false;
}

function isKycPdfUrl(url: string): boolean {
  return /\.pdf($|[?#])/i.test(url);
}

export function KycPdfPreview({
  url,
  admin = false,
  width = 280,
  height = 168,
}: {
  url: string;
  admin?: boolean;
  width?: number | string;
  height?: number;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState(false);
  const [blobUrl, setBlobUrl] = useState('');
  const title = t('profile.kyc_view_pdf', '查看 PDF 证件');

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    let objectUrl = '';
    setFailed(false);
    const client = admin ? adminRequest : request;
    const endpoint = admin ? '/users/kyc/file' : '/user/kyc/file';
    (client.get(endpoint, {
      params: { file_url: url },
      responseType: 'blob',
      skipErrorHandler: true,
    } as any) as unknown as Promise<Blob>)
      .then((blob) => {
        if (cancelled || !blob) return;
        const pdf = blob.type === 'application/pdf' ? blob : new Blob([blob], { type: 'application/pdf' });
        objectUrl = URL.createObjectURL(pdf);
        setBlobUrl(objectUrl);
      })
      .catch(() => {
        if (!cancelled) {
          setFailed(true);
          message.error(i18n.t('profile.kyc_pdf_load_failed', 'PDF 证件加载失败'));
        }
      });
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
      setBlobUrl('');
      setFailed(false);
    };
  }, [open, url, admin]);

  const isCompact = typeof width === 'number' && width < 120;
  return (
    <>
      <div
        role="button"
        tabIndex={0}
        onClick={() => setOpen(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            setOpen(true);
          }
        }}
        style={{
          width,
          maxWidth: '100%',
          height,
          borderRadius: 6,
          cursor: 'pointer',
          border: '1px solid var(--ant-color-border-secondary, rgba(255,255,255,0.12))',
          background: 'rgba(128,128,128,0.08)',
          display: 'flex',
          flexDirection: isCompact ? 'row' : 'column',
          alignItems: 'center',
          justifyContent: 'center',
          gap: isCompact ? 4 : 6,
          flexShrink: 0,
        }}
      >
        <FilePdfOutlined style={{ fontSize: isCompact ? 18 : 28, color: '#ff4d4f' }} />
        <Text type="secondary" style={{ fontSize: isCompact ? 11 : 12.5 }}>
          {isCompact ? 'PDF' : title}
        </Text>
      </div>
      <Modal
        open={open}
        onCancel={() => setOpen(false)}
        footer={null}
        width={880}
        destroyOnHidden
        centered
        title={title}
        styles={{ body: { padding: 0 } }}
      >
        {blobUrl ? (
          <iframe title={title} src={blobUrl} style={{ width: '100%', height: '72vh', border: 0, display: 'block' }} />
        ) : failed ? (
          <div style={{ padding: 32, textAlign: 'center' }}>
            <Text type="secondary">{t('profile.kyc_pdf_load_failed', 'PDF 证件加载失败')}</Text>
          </div>
        ) : (
          <div style={{ height: '72vh', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Spin />
          </div>
        )}
      </Modal>
    </>
  );
}

async function uploadKycFile(file: File, docField: string, targetUserId?: string): Promise<string> {
  const formData = new FormData();
  formData.append('file', file);
  formData.append('doc_field', docField);
  if (targetUserId) formData.append('target_user_id', targetUserId);
  const res = await (request.post('/user/kyc/upload', formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  }) as unknown as Promise<{ file_url: string }>);
  if (!res?.file_url) throw new Error(i18n.t('profile.kyc_upload_failed'));
  return res.file_url;
}

type DocUploadProps = {
  label: string;
  value?: string;
  onChange?: (url?: string) => void;
  docField: string;
  targetUserId?: string;
  disabled?: boolean;
};

export const DocUploadField: React.FC<DocUploadProps> = ({
  label, value, onChange, docField, targetUserId, disabled,
}) => {
  const { t } = useTranslation();
  const [uploading, setUploading] = useState(false);
  const isPdf = !!value && isKycPdfUrl(value);

  return (
    <div style={{ marginBottom: 16 }}>
      <div style={{ marginBottom: 8 }}>
        <Text>{label}</Text>
      </div>
      <Space direction="vertical" style={{ width: '100%' }}>
        {value ? (
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
            {isPdf ? (
              <KycPdfPreview url={value} admin={Boolean(targetUserId)} />
            ) : (
              <Image src={value} width={120} style={{ borderRadius: 6, objectFit: 'cover' }} />
            )}
            {!disabled && (
              <Button
                danger
                type="text"
                icon={<DeleteOutlined />}
                onClick={() => onChange?.(undefined)}
              >
                {t('profile.kyc_remove_file')}
              </Button>
            )}
          </div>
        ) : null}
        {!disabled && (
          <Upload
            showUploadList={false}
            accept=".jpg,.jpeg,.png,.pdf,image/jpeg,image/png,application/pdf"
            beforeUpload={async (file) => {
              if (!isAllowedKycDoc(file)) {
                message.error(t('profile.kyc_file_type_limit', '仅支持 JPG、JPEG、PNG 图片或 PDF'));
                return Upload.LIST_IGNORE;
              }
              if (file.size > KYC_DOC_MAX_BYTES) {
                message.error(t('profile.kyc_file_size_limit', '文件大小不能超过 5MB'));
                return Upload.LIST_IGNORE;
              }
              try {
                setUploading(true);
                const url = await uploadKycFile(file as File, docField, targetUserId);
                onChange?.(url);
                message.success(t('profile.kyc_upload_success'));
              } catch (e: any) {
                message.error(e?.message || t('profile.kyc_upload_failed'));
              } finally {
                setUploading(false);
              }
              return Upload.LIST_IGNORE;
            }}
          >
            <Button icon={<UploadOutlined />} loading={uploading}>
              {value ? t('profile.kyc_reupload_btn') : t('profile.kyc_upload_btn')}
            </Button>
          </Upload>
        )}
        {!disabled && (
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('profile.kyc_upload_hint', '支持 JPG、JPEG、PNG、PDF，单个文件不超过 5MB')}
          </Text>
        )}
      </Space>
    </div>
  );
};

type Props = {
  form: any;
  mode: 'admin' | 'user';
  targetUserId?: string;
  /** 用户端已通过时只读 */
  readOnly?: boolean;
  currentStatus?: UserKycStatus;
  kycEnabled?: boolean;
  personalKyc?: UserKyc | null;
  enterpriseKyc?: UserKyc | null;
  onKycTypeChange?: (type: UserKycType) => void;
  /** 是否处于重新实名模式 */
  isReKyc?: boolean;
  /** 是否隐藏主体类型选择（只查看/编辑当前实名主体详细信息） */
  hideTypeRadio?: boolean;
};

/** 实名表单字段区（挂到外部 Form 上） */
const UserKycFormFields: React.FC<Props> = ({
  form,
  mode,
  targetUserId,
  readOnly,
  currentStatus,
  kycEnabled = true,
  personalKyc,
  enterpriseKyc,
  onKycTypeChange,
  isReKyc = false,
  hideTypeRadio = false,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const palette = getDefaultInlinePalette(isLight);
  const kycType = (Form.useWatch('kyc_type', form) as UserKycType | undefined) || form.getFieldValue?.('kyc_type') || 'personal';
  const idDocType = Form.useWatch('id_doc_type', form) as KycIdDocType | undefined;
  const validityType = Form.useWatch('validity_type', form) as KycValidityType | undefined;

  const activeRecord = kycType === 'enterprise' ? enterpriseKyc : personalKyc;
  const effectiveStatus: UserKycStatus = (activeRecord?.status as UserKycStatus) || currentStatus || 'none';
  const isCurrentApproved = effectiveStatus === 'approved';
  // 用户模式下：若当前已认证且未处于重新实名模式，则为只读查看；若处于重新实名模式或未认证，则解锁可编辑
  const isFieldReadOnly = mode === 'user' ? (isCurrentApproved && !isReKyc) : (readOnly ?? false);

  const statusMetaMap: Record<UserKycStatus, { label: string; color: string }> = {
    none: { label: t('profile.kyc_status_none'), color: 'default' },
    pending: { label: t('profile.kyc_status_pending'), color: 'processing' },
    approved: { label: t('profile.kyc_status_approved'), color: 'success' },
    rejected: { label: t('profile.kyc_status_rejected'), color: 'error' },
    expired: { label: t('profile.kyc_status_expired'), color: 'warning' },
  };
  const statusMeta = statusMetaMap[effectiveStatus] || statusMetaMap.none;

  const idDocOptions: { value: KycIdDocType; label: string }[] = [
    { value: 'id_card', label: t('profile.kyc_doc_id_card') },
    { value: 'passport', label: t('profile.kyc_doc_passport') },
    { value: 'driver_license', label: t('profile.kyc_doc_driver_license') },
    { value: 'other', label: t('profile.kyc_doc_other') },
  ];

  const companyDocOptions: { value: KycCompanyDocType; label: string }[] = [
    { value: 'unified_social_credit_code', label: t('profile.kyc_company_doc_credit_code') },
    { value: 'other', label: t('profile.kyc_company_doc_other') },
  ];

  // 指定 hideTypeRadio 或纯只读查看且不支持切换时，不展示主体类型切换单选
  const showTypeRadio = !hideTypeRadio && (Boolean(onKycTypeChange) || !isFieldReadOnly);

  const userNoticeText =
    kycEnabled && mode === 'user'
      ? effectiveStatus === 'rejected'
        ? activeRecord?.reject_reason || form.getFieldValue('reject_reason') || t('profile.kyc_rejected_default_desc')
        : effectiveStatus === 'pending'
          ? (kycType === 'enterprise' ? t('profile.kyc_enterprise_pending_alert') : t('profile.kyc_personal_pending_alert'))
          : isCurrentApproved
            ? isReKyc
              ? t('profile.kyc_rekyc_alert_desc')
              : (kycType === 'enterprise' ? t('profile.kyc_enterprise_approved_readonly_alert') : t('profile.kyc_personal_approved_readonly_alert'))
            : null
      : null;

  useEffect(() => {
    const fieldsToClear: string[] = kycType === 'enterprise'
      ? ['real_name', 'id_doc_type', 'id_doc_number', 'personal_email', 'personal_phone']
      : ['company_name', 'company_doc_type', 'company_doc_number', 'company_email', 'company_phone'];
    form.setFields?.(fieldsToClear.map(name => ({ name, errors: [] })));
  }, [kycType, form]);

  return (
    <div style={{ marginTop: 8 }}>
      {(kycEnabled || isCurrentApproved) && effectiveStatus && effectiveStatus !== 'none' && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
          <Text type="secondary">
            {kycType === 'enterprise' ? t('profile.kyc_enterprise_status_label') : t('profile.kyc_personal_status_label')}
          </Text>
          <Tag
            color={mode === 'admin' ? statusMeta.color : undefined}
            style={
              mode === 'admin'
                ? { margin: 0 }
                : {
                    margin: 0,
                    background: isLight ? 'rgba(9, 9, 11, 0.04)' : 'rgba(255, 255, 255, 0.06)',
                    borderColor: palette.rowDivider,
                    color: palette.textSecondary,
                  }
            }
          >
            {statusMeta.label}
          </Tag>
          {mode === 'admin' && activeRecord?.is_default && (
            <Tag color="blue" style={{ margin: 0 }}>{t('profile.kyc_default_entity_tag')}</Tag>
          )}
        </div>
      )}
      {userNoticeText && (
        <div
          style={{
            padding: '8px 12px',
            borderRadius: 8,
            marginBottom: 14,
            fontSize: 12.5,
            lineHeight: 1.5,
            color: palette.textSecondary,
            background: isLight ? 'rgba(9, 9, 11, 0.03)' : 'rgba(255, 255, 255, 0.04)',
            border: `1px solid ${palette.rowDivider}`,
          }}
        >
          {userNoticeText}
        </div>
      )}

      {showTypeRadio ? (
        <Form.Item
          name="kyc_type"
          label={kycEnabled ? t('profile.kyc_select_entity_type_label') : t('profile.info_select_entity_type_label')}
          rules={[{ required: true, message: kycEnabled ? t('profile.kyc_select_entity_type_required') : t('profile.info_select_entity_type_required') }]}
          initialValue="personal"
        >
          <Radio.Group
            optionType="button"
            buttonStyle="solid"
            onChange={(e) => onKycTypeChange?.(e.target.value)}
          >
            <Radio.Button value="personal">
              {kycEnabled ? t('profile.kyc_radio_personal') : t('profile.info_radio_personal')}
            </Radio.Button>
            <Radio.Button value="enterprise">
              {kycEnabled ? t('profile.kyc_radio_enterprise') : t('profile.info_radio_enterprise')}
            </Radio.Button>
          </Radio.Group>
        </Form.Item>
      ) : (
        <Form.Item name="kyc_type" hidden>
          <Input />
        </Form.Item>
      )}

      {mode === 'admin' && (
        <Form.Item name="status" label={t('profile.kyc_status_label')} initialValue="approved">
          <Select
            options={[
              { value: 'none', label: t('profile.kyc_status_none') },
              { value: 'pending', label: t('profile.kyc_status_pending') },
              { value: 'approved', label: t('profile.kyc_status_approved') },
              { value: 'rejected', label: t('profile.kyc_status_rejected') },
              { value: 'expired', label: t('profile.kyc_status_expired') },
            ]}
          />
        </Form.Item>
      )}

      {/* 企业用户字段区：使用 display 控制显示隐藏，确保切换用户类型时已输入/已保存的数据不会被销毁 */}
      <div style={{ display: kycType === 'enterprise' ? 'block' : 'none' }}>
        <Form.Item
          name="company_name"
          label={t('profile.kyc_company_name_label')}
          rules={kycType === 'enterprise' ? [{ required: true, message: t('profile.kyc_company_name_required') }] : []}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_company_name_placeholder')} maxLength={120} />
        </Form.Item>
        <Form.Item
          name="company_doc_type"
          label={t('profile.kyc_company_doc_type_label')}
          initialValue="unified_social_credit_code"
          rules={kycType === 'enterprise' ? [{ required: true, message: t('profile.kyc_company_doc_type_required') }] : []}
        >
          <Select disabled={isFieldReadOnly} placeholder={t('profile.kyc_company_doc_type_required')} options={companyDocOptions} />
        </Form.Item>
        <Form.Item
          name="company_doc_number"
          label={t('profile.kyc_company_doc_no_label')}
          rules={kycType === 'enterprise' ? [{ required: true, message: t('profile.kyc_company_doc_no_required') }] : []}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_company_doc_no_placeholder')} maxLength={64} />
        </Form.Item>
        <Form.Item
          name="company_email"
          label={t('profile.kyc_company_email_label')}
          rules={
            kycType === 'enterprise'
              ? [
                  { required: true, message: t('profile.kyc_company_email_required') },
                  { type: 'email', message: t('profile.kyc_email_invalid') },
                ]
              : []
          }
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_company_email_placeholder')} maxLength={120} />
        </Form.Item>
        <Form.Item
          name="company_phone"
          label={t('profile.kyc_company_phone_label')}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_company_phone_placeholder')} maxLength={32} />
        </Form.Item>

        <Divider dashed titlePlacement="left" plain style={{ fontSize: 13, color: '#8c8c8c', margin: '20px 0 16px' }}>
          {t('profile.kyc_enterprise_scans_divider')}
        </Divider>
        <Form.Item name="business_license_url" style={{ marginBottom: 0 }}>
          <DocUploadField
            label={t('profile.kyc_business_license_upload_label')}
            docField="business_license"
            targetUserId={targetUserId}
            disabled={isFieldReadOnly}
          />
        </Form.Item>
        <Form.Item name="legal_notarization_url" style={{ marginBottom: 0 }}>
          <DocUploadField
            label={t('profile.kyc_legal_notarization_upload_label')}
            docField="legal_notarization"
            targetUserId={targetUserId}
            disabled={isFieldReadOnly}
          />
        </Form.Item>
      </div>

      {/* 个人用户字段区：使用 display 控制显示隐藏，确保切换用户类型时已输入/已保存的数据不会被销毁 */}
      <div style={{ display: kycType !== 'enterprise' ? 'block' : 'none' }}>
        <Form.Item
          name="real_name"
          label={t('profile.kyc_real_name_label')}
          rules={kycType !== 'enterprise' ? [{ required: true, message: t('profile.kyc_real_name_required') }] : []}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_real_name_placeholder')} maxLength={64} />
        </Form.Item>
        <Form.Item
          name="id_doc_type"
          label={t('profile.kyc_id_doc_type_label')}
          initialValue="id_card"
          rules={kycType !== 'enterprise' ? [{ required: true, message: t('profile.kyc_id_doc_type_required') }] : []}
        >
          <Select disabled={isFieldReadOnly} placeholder={t('profile.kyc_id_doc_type_placeholder')} options={idDocOptions} />
        </Form.Item>
        <Form.Item
          name="id_doc_number"
          label={t('profile.kyc_id_number_label')}
          rules={kycType !== 'enterprise' ? [{ required: true, message: t('profile.kyc_id_number_required') }] : []}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_id_number_placeholder')} maxLength={64} />
        </Form.Item>
        <Form.Item
          name="personal_email"
          label={t('profile.kyc_personal_email_label')}
          rules={
            kycType !== 'enterprise'
              ? [
                  { required: true, message: t('profile.kyc_personal_email_required') },
                  { type: 'email', message: t('profile.kyc_email_invalid') },
                ]
              : []
          }
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_personal_email_placeholder')} maxLength={120} />
        </Form.Item>
        <Form.Item
          name="personal_phone"
          label={t('profile.kyc_personal_phone_label')}
        >
          <Input disabled={isFieldReadOnly} placeholder={t('profile.kyc_personal_phone_placeholder')} maxLength={32} />
        </Form.Item>

        <Divider dashed titlePlacement="left" plain style={{ fontSize: 13, color: '#8c8c8c', margin: '20px 0 16px' }}>
          {t('profile.kyc_personal_scans_divider')}
        </Divider>
        <Form.Item name="id_doc_front_url" style={{ marginBottom: 0 }}>
          <DocUploadField
            label={idDocType === 'passport' ? t('profile.kyc_passport_page_upload_label') : idDocType === 'driver_license' ? t('profile.kyc_driver_license_front_upload_label') : t('profile.kyc_id_card_front_upload_label')}
            docField="id_doc_front"
            targetUserId={targetUserId}
            disabled={isFieldReadOnly}
          />
        </Form.Item>
        {(idDocType === 'id_card' || !idDocType) && (
          <Form.Item name="id_doc_back_url" style={{ marginBottom: 0 }}>
            <DocUploadField
              label={t('profile.kyc_id_card_back_upload_label')}
              docField="id_doc_back"
              targetUserId={targetUserId}
              disabled={isFieldReadOnly}
            />
          </Form.Item>
        )}
      </div>

      <Divider dashed titlePlacement="left" plain style={{ fontSize: 13, color: '#8c8c8c', margin: '20px 0 16px' }}>
        {t('profile.kyc_validity_divider')}
      </Divider>
      <Form.Item
        name="validity_type"
        label={t('profile.kyc_validity_field_label')}
        initialValue="long_term"
      >
        <Radio.Group disabled={isFieldReadOnly}>
          <Radio value="long_term">{t('profile.kyc_validity_long_term')}</Radio>
          <Radio value="expire_date">{t('profile.kyc_validity_by_expire_date')}</Radio>
        </Radio.Group>
      </Form.Item>
      {validityType === 'expire_date' && (
        <Form.Item
          name="expire_at"
          label={t('profile.kyc_expire_date_label')}
        >
          <DatePicker disabled={isFieldReadOnly} style={{ width: '100%' }} />
        </Form.Item>
      )}

      {mode === 'admin' && (
        <>
          <Divider dashed titlePlacement="left" plain style={{ fontSize: 13, color: '#8c8c8c', margin: '20px 0 16px' }}>
            {t('profile.kyc_admin_default_entity_divider')}
          </Divider>
          <Form.Item name="is_default" valuePropName="checked" label={t('profile.kyc_admin_set_default_label')}>
            <Switch disabled={isFieldReadOnly && !!activeRecord?.is_default} />
            <span style={{ marginLeft: 8, fontSize: 12, color: '#8c8c8c' }}>
              {t('profile.kyc_admin_set_default_desc')}
            </span>
          </Form.Item>
        </>
      )}

      {mode === 'admin' && (
        <>
          <Divider dashed titlePlacement="left" plain style={{ fontSize: 13, color: '#8c8c8c', margin: '20px 0 16px' }}>
            {t('profile.kyc_admin_review_divider')}
          </Divider>
          <Form.Item name="reject_reason" label={t('profile.kyc_admin_reject_reason_label')}>
            <Input.TextArea rows={2} placeholder={t('profile.kyc_admin_reject_reason_placeholder')} maxLength={500} />
          </Form.Item>
          <Form.Item name="admin_remark" label={t('profile.kyc_admin_remark_label')}>
            <Input.TextArea rows={2} placeholder={t('profile.kyc_admin_remark_placeholder')} maxLength={500} />
          </Form.Item>
        </>
      )}
    </div>
  );
};

export default UserKycFormFields;
