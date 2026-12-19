/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Modal, Button, Tag, Typography } from 'antd';
import {
  ShieldCheck,
  RotateCcw,
} from 'lucide-react';
import dayjs from 'dayjs';
import { useTranslation } from 'react-i18next';
import type { UserKyc, UserKycStatus } from '../types';
import { useThemeStore } from '../store/theme';
import { getDefaultInlinePalette } from './UserSettingsModal/inlineSectionUtils';
import { maskDocNumber } from '../utils/maskDocNumber';
import { formatApiDateTime } from '../utils/timedisplay';

const { Text } = Typography;

export interface UserKycDetailViewerProps {
  open: boolean;
  onClose: () => void;
  onReKyc?: () => void;
  kyc: UserKyc | null;
  isEn?: boolean;
  inline?: boolean;
  isMobile?: boolean;
}

const UserKycDetailViewer: React.FC<UserKycDetailViewerProps> = ({
  open,
  onClose,
  onReKyc,
  kyc,
  inline = false,
  isMobile = false,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const palette = getDefaultInlinePalette(isLight);

  if (!kyc) return null;

  const isEnterprise = kyc.kyc_type === 'enterprise';
  const status = (kyc.status as UserKycStatus) || 'none';

  const idDocLabelMap: Record<string, string> = {
    id_card: t('profile.kyc_doc_id_card'),
    passport: t('profile.kyc_doc_passport'),
    driver_license: t('profile.kyc_doc_driver_license'),
    other: t('profile.kyc_doc_other'),
  };

  const companyDocLabelMap: Record<string, string> = {
    unified_social_credit_code: t('profile.kyc_company_doc_credit_code'),
    business_license: t('profile.kyc_company_doc_business_license'),
    organization_code: t('profile.kyc_company_doc_org_code'),
    other: t('profile.kyc_company_doc_other'),
  };

  const statusMetaMap: Record<UserKycStatus, { label: string; color: string }> = {
    none: { label: t('profile.kyc_status_none'), color: 'default' },
    pending: { label: t('profile.kyc_status_pending'), color: 'processing' },
    approved: { label: t('profile.kyc_verified_official_badge'), color: 'success' },
    rejected: { label: t('profile.kyc_status_rejected'), color: 'error' },
    expired: { label: t('profile.kyc_status_expired'), color: 'warning' },
  };
  const statusMeta = statusMetaMap[status] || statusMetaMap.none;

  const docTypeLabel = isEnterprise
    ? companyDocLabelMap[kyc.company_doc_type || ''] || kyc.company_doc_type || t('profile.kyc_company_doc_credit_code')
    : idDocLabelMap[kyc.id_doc_type || ''] || kyc.id_doc_type || t('profile.kyc_doc_id_card');

  const mainName = isEnterprise ? kyc.company_name : kyc.real_name;
  const docNumber = isEnterprise ? kyc.company_doc_number : kyc.id_doc_number;
  const contactEmail = isEnterprise ? kyc.company_email : kyc.personal_email;
  const contactPhone = isEnterprise ? kyc.company_phone : kyc.personal_phone;

  const isExpiredByDate =
    kyc.validity_type === 'expire_date' && kyc.expire_at
      ? dayjs(kyc.expire_at).isBefore(dayjs())
      : false;

  const validityText =
    kyc.validity_type === 'expire_date' && kyc.expire_at
      ? `${t('profile.kyc_expires_on_prefix')}${kyc.expire_at.slice(0, 10)}`
      : t('profile.kyc_validity_long_term');

  const timeParts: string[] = [];
  if (kyc.submitted_at) {
    timeParts.push(`${t('users.kyc_submitted_prefix')} ${formatApiDateTime(kyc.submitted_at)}`);
  }
  if (kyc.reviewed_at) {
    timeParts.push(`${t('profile.kyc_reviewed_date_prefix')}${formatApiDateTime(kyc.reviewed_at)}`);
  }

  // 与外层个人中心卡片完全一致的单列 Key-Value 行结构（基础信息在前，详细认证信息顺延在后）
  const detailRows: Array<{
    key: string;
    label: string;
    alignTop?: boolean;
    content: React.ReactNode;
  }> = [
    {
      key: 'name',
      label: isEnterprise ? t('profile.kyc_company_name_label') : t('profile.kyc_real_name_label'),
      content: <Text style={{ color: palette.textPrimary }}>{mainName || t('profile.not_set')}</Text>,
    },
    {
      key: 'doc_type',
      label: isEnterprise ? t('profile.kyc_company_doc_type_label') : t('profile.kyc_id_doc_type_label'),
      content: <Text style={{ color: palette.textPrimary }}>{docTypeLabel}</Text>,
    },
    {
      key: 'doc_number',
      label: isEnterprise ? t('profile.kyc_company_tax_id_short_label') : t('profile.kyc_id_number_label'),
      content: (
        <Text
          style={{
            color: palette.textPrimary,
            fontFamily: docNumber ? 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace' : undefined,
          }}
        >
          {docNumber ? maskDocNumber(docNumber) : t('profile.not_set')}
        </Text>
      ),
    },
    {
      key: 'email',
      label: isEnterprise ? t('profile.kyc_company_email_label') : t('profile.kyc_personal_email_label'),
      content: <Text style={{ color: palette.textPrimary }}>{contactEmail || t('profile.not_set')}</Text>,
    },
    {
      key: 'phone',
      label: isEnterprise ? t('users.kyc_company_phone_label') : t('profile.kyc_personal_phone_label'),
      content: <Text style={{ color: palette.textPrimary }}>{contactPhone || t('profile.not_set')}</Text>,
    },
    {
      key: 'entity_type',
      label: t('users.kyc_entity_type_label'),
      content: (
        <Text style={{ color: palette.textPrimary }}>
          {isEnterprise ? t('profile.kyc_entity_type_enterprise') : t('profile.kyc_entity_type_personal')}
        </Text>
      ),
    },
    {
      key: 'status',
      label: t('profile.kyc_status_label'),
      content: (
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          <Tag color={statusMeta.color} style={{ margin: 0 }}>
            {statusMeta.label}
          </Tag>
          {inline && onReKyc && (
            <Button
              size="small"
              onClick={onReKyc}
              icon={<RotateCcw className="w-3 h-3" />}
              style={{
                height: 24,
                padding: '0 10px',
                fontSize: 12,
                borderRadius: 6,
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              {t('profile.kyc_reverify_btn')}
            </Button>
          )}
        </div>
      ),
    },
    {
      key: 'validity',
      label: t('profile.kyc_cert_validity_label'),
      content: (
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          <Text style={{ color: palette.textPrimary }}>{validityText}</Text>
          {isExpiredByDate && (
            <Tag color="warning" style={{ margin: 0 }}>
              {t('profile.kyc_status_expired')}
            </Tag>
          )}
        </div>
      ),
    },
  ];

  if (timeParts.length > 0) {
    detailRows.push({
      key: 'submit_review_time',
      label: t('users.kyc_col_submit_review'),
      content: (
        <div style={{ display: 'flex', alignItems: 'center', gap: '4px 16px', flexWrap: 'wrap' }}>
          {timeParts.map((part, idx) => (
            <Text key={idx} style={{ color: palette.textPrimary }}>
              {part}
            </Text>
          ))}
        </div>
      ),
    });
  }

  if (status === 'rejected' && kyc.reject_reason) {
    detailRows.push({
      key: 'reject_reason',
      label: t('profile.kyc_status_rejected'),
      content: <Text type="danger">{kyc.reject_reason}</Text>,
    });
  }

  const titleNode = (
    <div className="flex items-center gap-2 text-zinc-900 dark:text-zinc-100 font-semibold text-sm">
      <ShieldCheck className="w-4 h-4 text-zinc-600 dark:text-zinc-300" />
      <span>{t('profile.kyc_detail_modal_title')}</span>
    </div>
  );

  const detailBody = (
    <div>
      {detailRows.map((row, index) => (
        <div
          key={row.key}
          className="hover:bg-zinc-100/30 dark:hover:bg-zinc-800/30 transition-all duration-200"
          style={{
            borderTop: index > 0 ? `1px solid ${palette.rowDivider}` : undefined,
            display: 'flex',
            alignItems: row.alignTop ? 'flex-start' : 'center',
            gap: isMobile ? 12 : 16,
            padding: inline
              ? isMobile
                ? '14px 16px'
                : '15px 24px'
              : '12px 4px',
            minHeight: inline ? 54 : 44,
          }}
        >
          <div style={{ width: isMobile ? 108 : 140, flexShrink: 0, paddingTop: row.alignTop ? 2 : 0 }}>
            <Text style={{ color: palette.textSecondary }}>{row.label}</Text>
          </div>
          <div style={{ flex: 1, minWidth: 0, wordBreak: 'break-word' }}>
            {row.content}
          </div>
        </div>
      ))}
    </div>
  );

  if (inline) {
    return detailBody;
  }

  return (
    <Modal
      open={open}
      onCancel={onClose}
      width={640}
      destroyOnHidden
      centered
      title={titleNode}
      footer={
        <div className={`flex items-center w-full pt-2 ${onReKyc ? 'justify-between' : 'justify-end'}`}>
          {onReKyc && (
            <Button
              onClick={onReKyc}
              icon={<RotateCcw className="w-3.5 h-3.5" />}
            >
              {t('profile.kyc_reverify_btn')}
            </Button>
          )}
          <Button onClick={onClose}>
            {t('common.close')}
          </Button>
        </div>
      }
    >
      <div className="pt-1">{detailBody}</div>
    </Modal>
  );
};

export default UserKycDetailViewer;
