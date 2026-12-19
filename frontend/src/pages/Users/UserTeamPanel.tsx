/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Form, InputNumber, Typography, Tag, Spin, Radio } from 'antd';
import type { FormInstance } from 'antd';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../utils/request';

interface TeamRow {
  id: number;
  name: string;
  role: string;
  member_count: number;
}

const UserTeamPanel: React.FC<{ userId?: string; form: FormInstance; readOnly?: boolean }> = ({
  userId,
  form,
  readOnly = false,
}) => {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [teams, setTeams] = useState<TeamRow[]>([]);
  const [limits, setLimits] = useState<{ max_owned: number; max_joined: number; max_members: number; level_on: boolean }>({
    max_owned: 2,
    max_joined: 5,
    max_members: 10,
    level_on: false,
  });

  useEffect(() => {
    if (!userId) return;
    let cancelled = false;
    setLoading(true);
    request
      .get(`/users/${userId}/teams`)
      .then((res: any) => {
        if (cancelled) return;
        setTeams(res.teams || []);
        setLimits({
          max_owned: res.max_owned ?? 2,
          max_joined: res.max_joined ?? 5,
          max_members: res.max_members ?? 10,
          level_on: !!res.level_team_enabled,
        });
        const mode = res.enabled_override === 1 ? 'on' : res.enabled_override === 0 ? 'off' : 'inherit';
        form.setFieldsValue({
          team_enabled_mode: mode,
          team_max_owned_override: res.owned_override ?? null,
          team_max_joined_override: res.joined_override ?? null,
          team_max_members_override: res.members_override ?? null,
        });
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, form]);

  const owned = teams.filter((t) => t.role === 'owner');
  const joined = teams.filter((t) => t.role !== 'owner');

  return (
    <div style={{ marginTop: 8, display: 'flex', flexDirection: 'column', gap: 16 }}>
      <Form.Item name="team_enabled_mode" label={t('users.team_feature_label', '团队功能')} initialValue="inherit">
        <Radio.Group disabled={readOnly}>
          <Radio.Button value="inherit">{t('users.team_follow_level_status', '跟随等级（{{status}}）', { status: limits.level_on ? t('common.enabled', '已开启') : t('common.not_enabled', '未开启') })}</Radio.Button>
          <Radio.Button value="on">{t('users.team_enable_individual', '单独开启')}</Radio.Button>
          <Radio.Button value="off">{t('users.team_disable_individual', '单独关闭')}</Radio.Button>
        </Radio.Group>
      </Form.Item>
      <Typography.Text type="secondary">
        {t('users.team_override_desc_v2', '单独开启或关闭只对这个用户生效。名额留空跟随等级，当前生效上限：创建 {{maxOwned}} 个、加入 {{maxJoined}} 个、单团队人数 {{maxMembers}}。', {
          maxOwned: limits.max_owned,
          maxJoined: limits.max_joined,
          maxMembers: limits.max_members < 0 ? t('teams.unlimited_short', '不限') : `${limits.max_members}`,
        })}
      </Typography.Text>
      <Form.Item name="team_max_owned_override" label={t('users.team_max_owned_label', '可创建团队数')} extra={t('users.team_max_owned_extra', '留空跟随等级。0 表示这个人不能创建。')}>
        <InputNumber disabled={readOnly} style={{ width: '100%' }} min={0} max={1000} precision={0} placeholder={t('users.team_follow_level_placeholder', '跟随等级')} />
      </Form.Item>
      <Form.Item name="team_max_joined_override" label={t('users.team_max_joined_label', '可加入团队数')} extra={t('users.team_max_joined_extra', '留空跟随等级。不含自己创建的团队。')}>
        <InputNumber disabled={readOnly} style={{ width: '100%' }} min={0} max={1000} precision={0} placeholder={t('users.team_follow_level_placeholder', '跟随等级')} />
      </Form.Item>
      <Form.Item name="team_max_members_override" label={t('users.team_max_members_label', '单团队人数上限（含创建者）')} extra={t('users.team_max_members_extra', '留空跟随等级；填 -1 表示不限人数，填 0 或 1 表示不可邀请其他成员。')}>
        <InputNumber disabled={readOnly} style={{ width: '100%' }} min={-1} max={10000} precision={0} placeholder={t('users.team_follow_level_placeholder', '跟随等级')} />
      </Form.Item>
      {loading ? <Spin /> : (
        <>
          <div>
            <Typography.Text strong>{t('users.team_owned_title', '创建的团队')}</Typography.Text>
            <div style={{ marginTop: 8, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {owned.length === 0 ? <Typography.Text type="secondary">{t('users.team_owned_empty', '还没有创建团队')}</Typography.Text> : owned.map((row) => (
                <TeamLine key={row.id} team={row} />
              ))}
            </div>
          </div>
          <div>
            <Typography.Text strong>{t('users.team_joined_title', '加入的团队')}</Typography.Text>
            <div style={{ marginTop: 8, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {joined.length === 0 ? <Typography.Text type="secondary">{t('users.team_joined_empty', '还没有加入团队')}</Typography.Text> : joined.map((row) => (
                <TeamLine key={row.id} team={row} />
              ))}
            </div>
          </div>
        </>
      )}
    </div>
  );
};

const TeamLine: React.FC<{ team: TeamRow }> = ({ team }) => {
  const { t } = useTranslation();
  return (
    <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12, padding: '8px 12px', borderRadius: 8, border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
      <span>{team.name}</span>
      <span>
        <Tag>{t('user_analytics.people', '{{count}} 人', { count: team.member_count })}</Tag>
      </span>
    </div>
  );
};

export default UserTeamPanel;
