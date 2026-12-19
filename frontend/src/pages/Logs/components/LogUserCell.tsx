/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Space, Tag, Tooltip, Typography } from 'antd';
import { useTranslation } from 'react-i18next';

const { Text } = Typography;

interface LogUserRecord {
  user_id?: string | null;
  user_nickname?: string | null;
  user_admin_remark?: string | null;
  user_uid?: string | null;
  team_id?: number | null;
  team_name?: string | null;
  team_role?: string | null;
  team_disbanded?: number | null;
  team_member_left?: number | null;
  team_owner_nickname?: string | null;
  team_owner_uid?: string | null;
}

const COMPACT_TAG_STYLE: React.CSSProperties = {
  fontSize: 10,
  margin: 0,
  padding: '0 4px',
  lineHeight: '16px',
};

function resolveTeamMeta(record: LogUserRecord) {
  const teamId = Number(record.team_id || 0);
  const isTeam = teamId > 0;
  const isOwner = record.team_role === 'owner';
  const teamLabel = record.team_name?.trim() || `#${teamId}`;
  const isDisbanded = record.team_disbanded === 1;
  const isMemberLeft = !isOwner && record.team_member_left === 1;
  const ownerName = record.team_owner_nickname?.trim() || '';
  const ownerUid = record.team_owner_uid?.trim() || '';
  const ownerText = ownerName && ownerUid
    ? `${ownerName} (${ownerUid})`
    : ownerName || ownerUid;

  return {
    teamId,
    isTeam,
    isOwner,
    teamLabel,
    isDisbanded,
    isMemberLeft,
    ownerText,
  };
}

interface LogUserCellProps {
  record: LogUserRecord;
  isAdmin?: boolean;
  align?: 'start' | 'center' | 'end';
  /** 无 user_uid 时是否兜底展示 user_id */
  fallbackUserId?: boolean;
}

/** 日志与任务日志共用的用户单元格（个人调用保持精简，团队调用展示成员/创建者身份、团队名与扣费主号说明） */
export const LogUserCell: React.FC<LogUserCellProps> = ({
  record,
  isAdmin = false,
  align = 'start',
  fallbackUserId = false,
}) => {
  const { t } = useTranslation();
  const isEnd = align === 'end';
  const justify = align === 'end' ? 'flex-end' : align === 'center' ? 'center' : 'flex-start';

  const name = record.user_nickname || record.user_uid || record.user_id?.slice(0, 8) || '-';
  const remark = isAdmin ? record.user_admin_remark?.trim() : '';
  const {
    teamId,
    isTeam,
    isOwner,
    teamLabel,
    isDisbanded,
    isMemberLeft,
    ownerText,
  } = resolveTeamMeta(record);

  const roleLabel = isOwner
    ? t('logs.team_role_owner', '团队创建者')
    : t('logs.team_role_member', '团队成员');

  const teamTooltip = isTeam ? (
    <Space vertical size={2} style={{ fontSize: 12 }}>
      <span>
        {t('logs.team_space_tip', '团队空间：{{name}} (ID: {{id}})', { name: teamLabel, id: teamId })}
        {isDisbanded ? ` · ${t('logs.team_disbanded', '已解散')}` : ''}
      </span>
      <span>
        {t('logs.team_caller_role_tip', '调用身份：{{role}}', { role: roleLabel })}
        {isMemberLeft ? `（${t('logs.team_member_left', '已离团')}）` : ''}
      </span>
      <span>
        {isOwner
          ? t('logs.team_owner_billing_tip', '使用团队空间令牌发起，扣除团队创建者账户资金')
          : isAdmin && ownerText
            ? t('logs.team_member_payer_tip', '扣费主号：{{owner}}（成员令牌调用，由创建者主号扣费）', { owner: ownerText })
            : t('logs.team_member_billing_tip', '团队成员令牌调用，费用归属团队主号统一结算')}
      </span>
    </Space>
  ) : null;

  return (
    <Space vertical size={isEnd ? 2 : 1} align={align} style={{ width: '100%' }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: justify, flexWrap: 'wrap', gap: isEnd ? 4 : '1px 4px', maxWidth: '100%' }}>
        <Text
          style={{ fontSize: isEnd ? 14 : 10, maxWidth: isEnd ? 190 : 145 }}
          ellipsis={{ tooltip: remark ? `${name} ${remark}` : name }}
        >
          {name}
          {remark ? <Text type="secondary" style={{ fontSize: isEnd ? 13 : 10 }}> {remark}</Text> : null}
        </Text>
        {isTeam && (
          <Tag color={isOwner ? 'geekblue' : 'purple'} style={COMPACT_TAG_STYLE}>
            {roleLabel}
          </Tag>
        )}
        {isTeam && isMemberLeft && (
          <Tag style={COMPACT_TAG_STYLE}>{t('logs.team_member_left', '已离团')}</Tag>
        )}
      </div>

      {record.user_uid ? (
        <Text
          type="secondary"
          style={{ fontSize: isEnd ? 12 : 10, fontFamily: 'monospace' }}
          copyable={{ text: String(record.user_uid), tooltips: [t('logs.copy', '复制'), t('logs.copy_success', '已复制')] }}
        >
          UID: {record.user_uid}
        </Text>
      ) : fallbackUserId && record.user_id ? (
        <Text
          type="secondary"
          style={{ fontSize: isEnd ? 12 : 10, fontFamily: 'monospace' }}
          copyable={{ text: String(record.user_id), tooltips: [t('logs.copy', '复制'), t('logs.copy_success', '已复制')] }}
        >
          {record.user_id}
        </Text>
      ) : null}

      {isTeam && (
        <Tooltip title={teamTooltip}>
          <Tag
            color={isDisbanded ? 'default' : 'cyan'}
            style={{
              ...COMPACT_TAG_STYLE,
              cursor: 'help',
              maxWidth: isEnd ? 220 : 195,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {t('logs.team_badge', '团队 · {{name}}', { name: teamLabel })}
            {isDisbanded ? ` (${t('logs.team_disbanded', '已解散')})` : ''}
          </Tag>
        </Tooltip>
      )}

      {isTeam && isAdmin && !isOwner && ownerText && (
        <Text
          type="secondary"
          style={{ fontSize: isEnd ? 11.5 : 10, maxWidth: isEnd ? 220 : 195 }}
          ellipsis={{ tooltip: `${t('logs.team_payer_owner', '扣费主号')}: ${ownerText}` }}
        >
          {t('logs.team_payer_owner', '扣费主号')}: {ownerText}
        </Text>
      )}
    </Space>
  );
};

interface LogTeamAttributionProps {
  record: LogUserRecord;
  isAdmin?: boolean;
  compact?: boolean;
}

/** 详情展开区与媒体预览弹窗共用的团队归属标签与说明 */
export const LogTeamAttribution: React.FC<LogTeamAttributionProps> = ({
  record,
  isAdmin = false,
  compact = false,
}) => {
  const { t } = useTranslation();
  const {
    teamId,
    isTeam,
    isOwner,
    teamLabel,
    isDisbanded,
    isMemberLeft,
    ownerText,
  } = resolveTeamMeta(record);

  if (!isTeam) return null;

  const roleLabel = isOwner
    ? t('logs.team_role_owner', '团队创建者')
    : t('logs.team_role_member', '团队成员');

  return (
    <Space vertical size={4} style={{ width: '100%' }}>
      <Space size={[6, 4]} wrap align="center">
        <Tag color={isDisbanded ? 'default' : 'cyan'} style={compact ? COMPACT_TAG_STYLE : { margin: 0 }}>
          {t('logs.team_badge', '团队 · {{name}}', { name: teamLabel })} (ID: {teamId})
          {isDisbanded ? ` · ${t('logs.team_disbanded', '已解散')}` : ''}
        </Tag>
        <Tag color={isOwner ? 'geekblue' : 'purple'} style={compact ? COMPACT_TAG_STYLE : { margin: 0 }}>
          {roleLabel}
        </Tag>
        {isMemberLeft && (
          <Tag style={compact ? COMPACT_TAG_STYLE : { margin: 0 }}>
            {t('logs.team_member_left', '已离团')}
          </Tag>
        )}
      </Space>
      <Text type="secondary" style={{ fontSize: compact ? 11 : 12 }}>
        {isOwner
          ? t('logs.team_owner_billing_tip', '使用团队空间令牌发起，扣除团队创建者账户资金')
          : isAdmin && ownerText
            ? t('logs.team_member_payer_tip', '扣费主号：{{owner}}（成员令牌调用，由创建者主号扣费）', { owner: ownerText })
            : t('logs.team_member_billing_tip', '团队成员令牌调用，费用归属团队主号统一结算')}
      </Text>
    </Space>
  );
};
