import { decodeUserLevelDiscountMask } from '../../utils/userLevelDiscount';
import { formatShortEndAt, isUserDiscountExpired, orderedResolutionEntries, parseUserModelDiscounts } from './userModelDiscounts';
import React from 'react';
import i18n from '../../i18n';
import { Avatar, Radio, Space, Tag, Tooltip, Typography } from 'antd';
import type { FilterDropdownProps } from 'antd/es/table/interface';
import { FilterOutlined, UserOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { KYC_STATUS_META } from '../../components/UserKycFormFields';
import type { User, UserKycStatus } from '../../types';
import { formatApiDateTime } from '../../utils/timedisplay';

const { Text } = Typography;
export const isRealEmail = (email?: string | null) => !!email && !email.endsWith('@tokensbyte.local');
type DiscountModel = { mid: string; name?: string; model_id?: string; is_active?: number };

/** 判断用户等级是否启用了「用户等级折扣」（与后端 normalize_discount_mask 及 UserLevels.tsx 保持一致） */
export function isLevelDiscountEnabled(discountType?: number | null) {
  return (decodeUserLevelDiscountMask(discountType) & 1) !== 0;
}

/** 模型折扣 Tag：悬停一眼看全模型名与倍率（支持分分辨率与到期时间展示） */
export function ModelDiscountHoverTag({
  modelDiscounts,
  models,
  unlistedModels = [],
  siteTz = 'Asia/Shanghai',
  compact,
}: {
  modelDiscounts?: string | Record<string, number> | null;
  models: DiscountModel[];
  unlistedModels?: DiscountModel[];
  siteTz?: string;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const parsedMap = parseUserModelDiscounts(typeof modelDiscounts === 'object' && modelDiscounts ? JSON.stringify(modelDiscounts) : modelDiscounts);
  const entries = Object.entries(parsedMap);
  if (!entries.length) return null;

  const tip = (
    <div style={{ maxHeight: 280, overflowY: 'auto' }}>
      {entries.map(([mid, cfg]) => {
        const match = models.find((m) => m.mid === mid);
        const archived = match ? undefined : unlistedModels.find((m) => m.mid === mid);
        const model = match || archived;
        const name = model?.name || model?.model_id || mid;
        const delisted = !match;
        const isDisabled = !!match && match.is_active === 0;
        const expired = isUserDiscountExpired(cfg.end_at, siteTz);
        const resEntries = orderedResolutionEntries(cfg.resolution_discounts as Record<string, number> | undefined);
        const hasCacheReadDisc = cfg.cache_read_discount != null && Number(cfg.cache_read_discount) > 0;
        const rateSummary = resEntries.length > 0
          ? resEntries.map(([rk, rv]) => `${rk} ${rv}x`).join(' / ')
          : hasCacheReadDisc
            ? (cfg.discount != null
              ? `${cfg.discount}x · ${t('users.cache_read_rate_short', { rate: cfg.cache_read_discount, defaultValue: `读缓 ${cfg.cache_read_discount}x` })}`
              : t('users.cache_read_rate_short', { rate: cfg.cache_read_discount, defaultValue: `读缓 ${cfg.cache_read_discount}x` }))
            : `${cfg.discount ?? '-'}x`;
        const rateCandidates: number[] = resEntries.length > 0
          ? resEntries.map(([, rv]) => rv)
          : [
            ...(cfg.discount != null ? [cfg.discount] : []),
            ...(hasCacheReadDisc ? [Number(cfg.cache_read_discount)] : []),
          ];
        const minRate = rateCandidates.length > 0 ? Math.min(...rateCandidates) : 1;
        const endShort = formatShortEndAt(cfg.end_at);
        return (
          <div key={mid} style={{ padding: '3px 0', fontSize: 12 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
              <span style={{ opacity: delisted || isDisabled || expired ? 0.65 : 0.9 }}>
                {name}
                {delisted && (
                  <span style={{ marginLeft: 6, fontSize: 10, padding: '1px 4px', borderRadius: 3, background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)' }}>
                    {t('users.model_delisted', '已下架')}
                  </span>
                )}
                {isDisabled && (
                  <span style={{ marginLeft: 6, fontSize: 10, padding: '1px 4px', borderRadius: 3, background: 'rgba(255,255,255,0.15)', border: '1px solid rgba(255,255,255,0.2)' }}>
                    {t('common.disabled', '已禁用')}
                  </span>
                )}
                {expired && (
                  <span style={{ marginLeft: 6, fontSize: 10, padding: '1px 4px', borderRadius: 3, background: 'rgba(255,77,79,0.22)', border: '1px solid rgba(255,77,79,0.4)', color: '#ffa39e' }}>
                    {t('users.discount_expired_tag', '已过期')}
                  </span>
                )}
              </span>
              <span style={{ fontWeight: 500, flexShrink: 0, color: expired ? 'rgba(255,255,255,0.45)' : (minRate < 1 ? '#52c41a' : minRate > 1 ? '#ff4d4f' : undefined) }}>
                {rateSummary}
              </span>
            </div>
            {endShort && (
              <div style={{ fontSize: 10.5, opacity: 0.65, marginTop: 1 }}>
                {expired
                  ? t('users.discount_expired_at_short', '已于 {{end}} 到期', { end: endShort })
                  : t('users.discount_until_short', '截止 {{end}}', { end: endShort })}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );

  return (
    <Tooltip title={tip} placement="right" overlayStyle={{ maxWidth: 420 }}>
      <Tag color="orange" style={{ alignSelf: 'flex-start', marginTop: compact ? 0 : 4, marginInlineEnd: 0, fontSize: 11, cursor: 'default', padding: '0 6px', lineHeight: '20px' }}>
        {compact ? t('users.discount_set_compact', '已设({{count}})', { count: entries.length }) : t('users.model_discount_count', '模型折扣({{count}})', { count: entries.length })}
      </Tag>
    </Tooltip>
  );
}

const KYC_TAG_STYLE: React.CSSProperties = { fontSize: 11, padding: '0 4px', margin: 0, whiteSpace: 'nowrap' };

function kycListStatus(status?: string | null, approvedFallback?: boolean): UserKycStatus | null {
  if (status && status !== 'none') return status as UserKycStatus;
  if (approvedFallback) return 'approved';
  return null;
}

export function KycStatusTags({ record, onOpen }: {
  record: Pick<User, 'kyc_personal_status' | 'kyc_enterprise_status' | 'kyc_personal' | 'kyc_enterprise'>;
  onOpen?: () => void;
}) {
  const style = onOpen ? { ...KYC_TAG_STYLE, cursor: 'pointer' } : KYC_TAG_STYLE;
  const openKyc = onOpen ? (e: React.MouseEvent) => {
    e.stopPropagation();
    onOpen();
  } : undefined;
  const items: { key: string; typeLabel: string; status: UserKycStatus }[] = [];
  const personal = kycListStatus(record.kyc_personal_status, record.kyc_personal);
  const enterprise = kycListStatus(record.kyc_enterprise_status, record.kyc_enterprise);
  if (personal) items.push({ key: 'personal', typeLabel: '个人', status: personal });
  if (enterprise) items.push({ key: 'enterprise', typeLabel: '企业', status: enterprise });

  if (items.length === 0) {
    return <Tag style={style} onClick={openKyc}>未实名</Tag>;
  }
  return (
    <>
      {items.map((item) => {
        const meta = KYC_STATUS_META[item.status] || KYC_STATUS_META.none;
        return (
          <Tag key={item.key} color={meta.color} style={style} onClick={openKyc}>
            {item.typeLabel}{meta.label}
          </Tag>
        );
      })}
    </>
  );
}

const KYC_FILTER_STATUSES = ['pending', 'approved', 'rejected', 'expired'] as const;
type KycFilterStatus = (typeof KYC_FILTER_STATUSES)[number];
type KycFilterKind = 'personal' | 'enterprise';
type ActiveKycFilter = 'unverified' | `${KycFilterKind}:${KycFilterStatus}`;
export type UserKycFilter = 'all' | ActiveKycFilter;

export const KYC_FILTER_KEYS: readonly ActiveKycFilter[] = [
  'unverified',
  ...(['personal', 'enterprise'] as const).flatMap((kind) =>
    KYC_FILTER_STATUSES.map((status) => `${kind}:${status}` as ActiveKycFilter),
  ),
];

export function kycFilterLabel(key: ActiveKycFilter): string {
  if (key === 'unverified') return i18n.t('users.kyc_unverified', '未实名');
  const [kind, status] = key.split(':') as [KycFilterKind, KycFilterStatus];
  const typeLabel = kind === 'personal'
    ? i18n.t('invoices_page.type_personal', '个人')
    : i18n.t('invoices_page.type_enterprise', '企业');
  return `${typeLabel}${KYC_STATUS_META[status].label}`;
}

export function kycFilterColor(key: ActiveKycFilter): string | undefined {
  if (key === 'unverified') return undefined;
  return KYC_STATUS_META[key.slice(key.indexOf(':') + 1) as KycFilterStatus]?.color;
}

/** 与用户名旁实名标签一一对应。未实名=个人和企业都没有记录；其余按主体+状态各自命中，双实名并存时两边都能筛到。 */
export function matchesKycFilter(user: User, filter: UserKycFilter): boolean {
  if (filter === 'all') return true;
  const personal = kycListStatus(user.kyc_personal_status, user.kyc_personal);
  const enterprise = kycListStatus(user.kyc_enterprise_status, user.kyc_enterprise);
  if (filter === 'unverified') return !personal && !enterprise;
  const status = filter.slice(filter.indexOf(':') + 1);
  return (filter.startsWith('enterprise:') ? enterprise : personal) === status;
}

export const USER_TYPE_META: Record<string, { readonly label: string; color: string }> = {
  self_dev: { get label() { return i18n.t('users.user_type_self_dev', '自拓'); }, color: 'green' },
  existing: { get label() { return i18n.t('users.user_type_existing', '存量'); }, color: 'orange' },
  official: { get label() { return i18n.t('users.user_type_official', '官网'); }, color: 'blue' },
  assigned: { get label() { return i18n.t('users.user_type_assigned', '指派'); }, color: 'purple' },
};

export const USER_TYPE_OPTIONS = [
  { value: 'self_dev', get label() { return i18n.t('users.user_type_self_dev', '自拓'); } },
  { value: 'existing', get label() { return i18n.t('users.user_type_existing', '存量'); } },
  { value: 'official', get label() { return i18n.t('users.user_type_official', '官网'); } },
  { value: 'assigned', get label() { return i18n.t('users.user_type_assigned', '指派'); } },
];

export function renderUserTypeTag(userType?: string | null, onClick?: () => void) {
  const meta = USER_TYPE_META[userType || 'official'] || USER_TYPE_META.official;
  return (
    <Tag
      color={meta.color}
      style={{ margin: 0, cursor: onClick ? 'pointer' : undefined }}
      onClick={onClick ? (e) => { e.stopPropagation(); onClick(); } : undefined}
    >
      {meta.label}
    </Tag>
  );
}


const statusStyle = { fontSize: 11, padding: '0 4px', margin: 0, whiteSpace: 'nowrap' } as const;

export function UserNameCell({ record, referrer, showKyc, onOpen, onOpenBinding, onOpenKyc, children }: {
  record: Pick<User, 'username' | 'totp_enabled' | 'referred_by' | 'kyc_personal_status' | 'kyc_enterprise_status' | 'kyc_personal' | 'kyc_enterprise'> & { avatar?: string | null; nickname?: string | null; is_active?: boolean | number };
  referrer?: { username: string; nickname?: string | null; uid: string; id?: string };
  showKyc?: boolean;
  onOpen?: () => void;
  onOpenBinding?: () => void;
  onOpenKyc?: () => void;
  children?: React.ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div style={{ display: 'flex', flexDirection: 'column' }}>
      <Space align="center" style={{ flexWrap: 'wrap' }}>
        <Avatar size={22} src={record.avatar || undefined} icon={<UserOutlined />} />
        {onOpen ? (
          <a onClick={onOpen} style={{ color: 'inherit' }}>
            <Text strong style={{ cursor: 'pointer' }}>{record.username}</Text>
          </a>
        ) : <Text strong>{record.username}</Text>}
        {record.nickname && <Text type="secondary">({record.nickname})</Text>}
        {record.is_active !== undefined && <Tag color={record.is_active ? 'success' : 'error'} style={statusStyle}>
          {record.is_active ? t('common.active') : t('common.disabled')}
        </Tag>}
        {record.totp_enabled === 1 && (
          <Tag color="cyan" style={{ ...statusStyle, cursor: onOpenBinding ? 'pointer' : undefined }} onClick={onOpenBinding}>2FA</Tag>
        )}
        {showKyc && <KycStatusTags record={record} onOpen={onOpenKyc} />}
      </Space>
      {(referrer || record.referred_by) && (
        <Text type="secondary" style={{ fontSize: '12px', marginTop: 4 }}>
          推荐人: {referrer ? `${referrer.username}${referrer.nickname ? ` (${referrer.nickname})` : ''} (UID: ${referrer.uid || referrer.id})` : record.referred_by}
        </Text>
      )}
      {children}
    </div>
  );
}

type ContactKind = 'email' | 'mobile' | 'wechat' | 'ip';

export function UserRegistrationCell({ record, renderContact, renderIp, ipExtras, labels }: {
  record: { email?: string | null; mobile?: string | null; wechat_id?: string | null; wechat_name?: string | null; register_ip?: string | null; created_at: string; updated_at?: string | null };
  renderContact?: (kind: ContactKind, value: string, opts?: { displayText?: string }) => React.ReactNode;
  renderIp?: (ip: string) => React.ReactNode;
  ipExtras?: React.ReactNode;
  labels?: Partial<Record<'email' | 'mobile' | 'wechat' | 'ip' | 'created' | 'updated' | 'unknown', string>>;
}) {
  const contacts = [
    { kind: 'email', label: labels?.email ?? '邮箱', value: isRealEmail(record.email) ? record.email : null },
    { kind: 'mobile', label: labels?.mobile ?? '手机号', value: record.mobile },
    { kind: 'wechat', label: labels?.wechat ?? '微信', value: record.wechat_id },
  ] as const;
  return (
    <Space vertical size={2} style={{ fontSize: '13px' }}>
      {contacts.map(({ kind, label, value }) => {
        if (!value) return null;
        const wechatName = kind === 'wechat' ? record.wechat_name : undefined;
        return (
          <div key={kind} style={{ display: 'flex', alignItems: 'center', minWidth: 0 }}>
            <Text type="secondary" style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>{label}: </Text>
            <span style={{ marginLeft: 4, minWidth: 0, display: 'inline-flex', alignItems: 'center' }}>
              {renderContact ? renderContact(kind, value, wechatName ? { displayText: `${wechatName} (${value.slice(0, 8)}…)` } : undefined) : (
                <Text type="secondary" style={kind === 'mobile' ? undefined : { maxWidth: 220 }}
                  ellipsis={kind === 'mobile' ? undefined : { tooltip: wechatName ? `${wechatName} (${value})` : value }}>
                  {wechatName || value}
                </Text>
              )}
            </span>
          </div>
        );
      })}
      <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: '2px 4px' }}>
        <Text type="secondary" style={{ whiteSpace: 'nowrap' }}>{labels?.ip ?? '注册 IP'}: </Text>
        <span style={{ display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', gap: 4, minWidth: 0 }}>
          {record.register_ip ? (renderIp?.(record.register_ip) ?? renderContact?.('ip', record.register_ip) ?? <Text type="secondary">{record.register_ip}</Text>) : <Text type="secondary">{labels?.unknown ?? '未知'}</Text>}
          {ipExtras}
        </span>
      </div>
      <Text type="secondary" style={{ fontSize: 11.5, lineHeight: 1.35, whiteSpace: 'nowrap' }}>{labels?.created ?? '加入时间'}: {formatApiDateTime(record.created_at)}</Text>
      <Text type="secondary" style={{ fontSize: 11.5, lineHeight: 1.35, whiteSpace: 'nowrap' }}>{labels?.updated ?? '最后活跃'}: {record.updated_at ? formatApiDateTime(record.updated_at) : (labels?.unknown ?? '未知')}</Text>
    </Space>
  );
}

export function UserLevelCell({ group, level, userType, onOpenType }: {
  group?: string;
  level?: { name: string; discount?: number | null; discount_type?: number | null };
  userType?: string | null;
  onOpenType?: () => void;
}) {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: '4px' }}>
      <Space size={4} wrap>
        <Tag color={group === 'vip' ? 'gold' : group === 'partner' ? 'cyan' : 'default'} style={{ margin: 0 }}>
          {level?.name ?? (group || 'default').toUpperCase()}
        </Tag>
        {renderUserTypeTag(userType, onOpenType)}
      </Space>
      {level?.discount != null && (
        <Text type="secondary" style={{ fontSize: '12px' }}>
          折扣倍率: {level.discount}x{!isLevelDiscountEnabled(level.discount_type) && ' (未启用)'}
        </Text>
      )}
    </div>
  );
}

export function userTypeColumnFilter(title: string, filter?: { value: string; onChange: (value: string) => void }) {
  if (!filter) return { title };
  const meta = filter.value !== 'all' ? USER_TYPE_META[filter.value] : undefined;
  return {
    title: meta ? (
      <Space size={4}>
        <span>{title}</span>
        <Tag color={meta.color} closable onClose={(e) => {
          e.preventDefault();
          e.stopPropagation();
          filter.onChange('all');
        }} style={{ margin: 0, fontSize: 11, padding: '0 4px', lineHeight: '18px' }}>
          {meta.label}
        </Tag>
      </Space>
    ) : title,
    filterDropdown: ({ setSelectedKeys, confirm }: FilterDropdownProps) => (
      <div style={{ padding: '8px 12px' }}>
        <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginBottom: 6 }}>用户类型</div>
        <Radio.Group value={filter.value} onChange={(e) => {
          filter.onChange(e.target.value);
          setSelectedKeys([e.target.value]);
          confirm();
        }} style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          <Radio value="all">全部类型</Radio>
          {USER_TYPE_OPTIONS.map(({ value, label }) => <Radio key={value} value={value}>{label}</Radio>)}
        </Radio.Group>
      </div>
    ),
    filterIcon: () => <FilterOutlined style={{ color: filter.value !== 'all' ? '#1677ff' : undefined }} />,
  };
}

export function UserRemark({ remark, onChange }: { remark?: string | null; onChange?: (value: string) => void }) {
  if (!remark && !onChange) return null;
  return (
    <div style={{ maxWidth: 280, display: 'flex', marginTop: 4 }}>
      <Text type="secondary" style={{ fontSize: '12px', width: '100%' }}
        ellipsis={{ tooltip: remark || '添加备注' }}
        editable={onChange ? { text: remark || '', onChange, tooltip: '点击编辑用户备注', triggerType: ['icon'] } : undefined}>
        {remark || '添加备注'}
      </Text>
    </div>
  );
}
