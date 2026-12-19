/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Button, Checkbox, Divider, Space, Switch, Tag, Typography } from 'antd';
import { SaveOutlined } from '@ant-design/icons';
import type { UserLevel } from '../../../types';
import {
  MP_SUPER_ADMIN_LEVEL_ID,
  MP_SUPER_ADMIN_LEVEL_NAME,
} from '../shared/MpLevelSelectCell';

const { Text } = Typography;

type AdminSwitchMode = 'all' | 'custom' | 'none';
type UserSwitchMode = 'none' | 'all' | 'custom';

interface AdminGroupItem {
  id: number;
  name: string;
  description?: string;
}

interface MarketplaceUserViewSavePayload {
  enabled: boolean;
  adminLevelsRule: string;
  userLevelsRule: string;
}

interface MarketplaceUserViewTabProps {
  enabled: boolean;
  adminLevelsRule: string;
  userLevelsRule: string;
  levels: UserLevel[];
  adminGroups: AdminGroupItem[];
  isLight: boolean;
  saving?: boolean;
  onSave: (payload: MarketplaceUserViewSavePayload) => Promise<void> | void;
}

function parseAdminSwitchRule(rawVal: string): { mode: AdminSwitchMode; selected: number[] } {
  const raw = String(rawVal ?? 'all').trim();
  if (!raw || raw.toLowerCase() === 'all') {
    return { mode: 'all', selected: [] };
  }
  if (raw.toLowerCase() === 'none') {
    return { mode: 'none', selected: [] };
  }
  const seen = new Set<number>();
  const selected: number[] = [];
  for (const part of raw.split(',')) {
    const n = Number(part.trim());
    if (!Number.isFinite(n) || n === 0) continue;
    // 兼容编码形式的管理员组 ID（-1000 - group_id）
    const normalized = n < -1000 ? -1000 - n : n;
    if (!seen.has(normalized)) {
      seen.add(normalized);
      selected.push(normalized);
    }
  }
  if (selected.length === 0) {
    return { mode: 'none', selected: [] };
  }
  return { mode: 'custom', selected };
}

function parseUserSwitchRule(rawVal: string): { mode: UserSwitchMode; selected: string[] } {
  const raw = String(rawVal ?? 'none').trim();
  if (!raw || raw.toLowerCase() === 'none') {
    return { mode: 'none', selected: [] };
  }
  if (raw.toLowerCase() === 'all') {
    return { mode: 'all', selected: [] };
  }
  const selected = Array.from(
    new Set(
      raw
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean),
    ),
  );
  if (selected.length === 0) {
    return { mode: 'none', selected: [] };
  }
  return { mode: 'custom', selected };
}

const MarketplaceUserViewTab: React.FC<MarketplaceUserViewTabProps> = ({
  enabled,
  adminLevelsRule,
  userLevelsRule,
  levels,
  adminGroups,
  isLight,
  saving = false,
  onSave,
}) => {
  const [draftEnabled, setDraftEnabled] = useState<boolean>(enabled);
  const [adminMode, setAdminMode] = useState<AdminSwitchMode>(() => parseAdminSwitchRule(adminLevelsRule).mode);
  const [selectedAdminIds, setSelectedAdminIds] = useState<number[]>(
    () => parseAdminSwitchRule(adminLevelsRule).selected,
  );
  const [userMode, setUserMode] = useState<UserSwitchMode>(() => parseUserSwitchRule(userLevelsRule).mode);
  const [selectedUserTokens, setSelectedUserTokens] = useState<string[]>(
    () => parseUserSwitchRule(userLevelsRule).selected,
  );

  useEffect(() => {
    setDraftEnabled(enabled);
  }, [enabled]);

  useEffect(() => {
    const parsed = parseAdminSwitchRule(adminLevelsRule);
    setAdminMode(parsed.mode);
    setSelectedAdminIds(parsed.selected);
  }, [adminLevelsRule]);

  useEffect(() => {
    const parsed = parseUserSwitchRule(userLevelsRule);
    setUserMode(parsed.mode);
    setSelectedUserTokens(parsed.selected);
  }, [userLevelsRule]);

  const cardBg = isLight ? '#fff' : '#141414';
  const cardBorder = isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)';
  const dividerColor = isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)';
  const titleColor = isLight ? '#1f2937' : '#fff';
  const subColor = isLight ? 'rgba(0,0,0,0.42)' : 'rgba(255,255,255,0.42)';
  const hintColor = isLight ? 'rgba(0,0,0,0.34)' : 'rgba(255,255,255,0.34)';
  const itemBorder = isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)';

  const adminOptionList = useMemo(
    () => [
      {
        id: MP_SUPER_ADMIN_LEVEL_ID,
        name: MP_SUPER_ADMIN_LEVEL_NAME,
        description: '系统最高权限管理员',
        isSuper: true,
      },
      ...adminGroups.map((ag) => ({
        id: ag.id,
        name: ag.name,
        description: ag.description,
        isSuper: false,
      })),
    ],
    [adminGroups],
  );

  const selectedAdminValidCount = useMemo(
    () => adminOptionList.filter((item) => selectedAdminIds.includes(item.id)).length,
    [adminOptionList, selectedAdminIds],
  );

  const selectedUserValidCount = useMemo(() => {
    if (levels.length === 0) return selectedUserTokens.length;
    return levels.filter(
      (lv) => selectedUserTokens.includes(String(lv.id)) || selectedUserTokens.includes(lv.group_key),
    ).length;
  }, [levels, selectedUserTokens]);

  const handleSaveClick = async () => {
    const nextAdminRule =
      adminMode === 'all'
        ? 'all'
        : adminMode === 'none'
          ? 'none'
          : selectedAdminIds.length > 0
            ? selectedAdminIds.join(',')
            : 'none';
    const nextUserRule =
      userMode === 'all'
        ? 'all'
        : userMode === 'none'
          ? 'none'
          : selectedUserTokens.length > 0
            ? selectedUserTokens.join(',')
            : 'none';
    await onSave({
      enabled: draftEnabled,
      adminLevelsRule: nextAdminRule,
      userLevelsRule: nextUserRule,
    });
  };

  return (
    <div style={{ maxWidth: 860, paddingBottom: 32 }}>
      {/* 功能说明 */}
      <div
        style={{
          background: isLight ? 'rgba(22,119,255,0.05)' : 'rgba(22,119,255,0.1)',
          border: '1px solid rgba(22,119,255,0.22)',
          borderRadius: 8,
          padding: '12px 16px',
          marginBottom: 16,
        }}
      >
        <Text strong style={{ color: isLight ? '#1677ff' : '#69b1ff', fontSize: 13 }}>
          广场用户视角说明
        </Text>
        <Text
          style={{
            color: isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.75)',
            fontSize: 12,
            display: 'block',
            marginTop: 4,
            lineHeight: 1.65,
          }}
        >
          1. 开启后，获得授权的<strong>管理员等级</strong>或<strong>指定普通用户等级</strong>在浏览模型广场时，可在左侧菜单顶部通过「浏览视角」切换预览不同用户等级可见的模型列表、定价、实时报价与可用度。<br />
          2. 默认开启且仅对所有管理员等级开放，普通用户等级默认全部关闭；视角切换仅用于广场页面只读浏览预览，不影响账号实际的 API 模型调用权限与计费结算。
        </Text>
      </div>

      {/* 1. 总开关 */}
      <div
        style={{
          background: cardBg,
          borderRadius: 8,
          border: cardBorder,
          padding: '16px 20px',
          marginBottom: 16,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 12,
        }}
      >
        <div style={{ flex: '1 1 260px', minWidth: 0 }}>
          <Text strong style={{ color: titleColor, fontSize: 14 }}>
            开启广场用户视角切换功能
          </Text>
          <br />
          <Text style={{ color: subColor, fontSize: 12 }}>
            关闭后将对所有管理员和普通用户隐藏模型广场左侧「浏览视角」切换入口，并忽略所有视角预览请求（已勾选的等级配置会保留）
          </Text>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          <Tag color={draftEnabled ? 'success' : 'default'} style={{ margin: 0 }}>
            {draftEnabled ? '已开启' : '已关闭'}
          </Tag>
          <Switch checked={draftEnabled} onChange={setDraftEnabled} />
        </div>
      </div>

      {/* 2. 管理员等级使用权限（默认全开启） */}
      <div
        style={{
          background: cardBg,
          borderRadius: 8,
          border: cardBorder,
          padding: '20px',
          marginBottom: 16,
          opacity: draftEnabled ? 1 : 0.62,
          transition: 'opacity 0.15s',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
          <div>
            <Text strong style={{ color: titleColor, fontSize: 14 }}>
              管理员等级使用权限
            </Text>
            <br />
            <Text style={{ color: subColor, fontSize: 12 }}>
              设置哪些管理员等级在模型广场左侧菜单可使用「浏览视角」切换不同普通用户等级（默认对所有管理员等级开启）
            </Text>
          </div>
          {!draftEnabled && (
            <Tag color="default" style={{ margin: 0 }}>
              总开关已关闭
            </Tag>
          )}
        </div>
        <Divider style={{ borderColor: dividerColor, margin: '14px 0' }} />

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: adminMode === 'all' ? '1px solid rgba(114,46,209,0.4)' : cardBorder,
            background: adminMode === 'all' ? 'rgba(114,46,209,0.06)' : 'transparent',
            cursor: 'pointer',
            marginBottom: 8,
            transition: 'all 0.15s',
          }}
          onClick={() => setAdminMode('all')}
        >
          <Checkbox checked={adminMode === 'all'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>对所有管理员等级开启（默认）</Text>
          </Checkbox>
          <Text style={{ color: hintColor, fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
            超级管理员及所有管理员等级在模型广场左侧菜单均可切换预览不同普通用户等级视角
          </Text>
        </div>

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: adminMode === 'custom' ? '1px solid rgba(114,46,209,0.4)' : cardBorder,
            background: adminMode === 'custom' ? 'rgba(114,46,209,0.06)' : 'transparent',
            cursor: 'pointer',
            marginBottom: 8,
            transition: 'all 0.15s',
          }}
          onClick={() => setAdminMode('custom')}
        >
          <Checkbox checked={adminMode === 'custom'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>仅指定管理员等级开启</Text>
          </Checkbox>
        </div>

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: adminMode === 'none' ? '1px solid rgba(114,46,209,0.4)' : cardBorder,
            background: adminMode === 'none' ? 'rgba(114,46,209,0.06)' : 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
          }}
          onClick={() => setAdminMode('none')}
        >
          <Checkbox checked={adminMode === 'none'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>关闭管理员使用</Text>
          </Checkbox>
          <Text style={{ color: hintColor, fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
            不对任何管理员等级展示左侧「浏览视角」切换入口
          </Text>
        </div>

        {adminMode === 'custom' && (
          <div style={{ marginTop: 14 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
              <Text style={{ color: subColor, fontSize: 12 }}>
                已选择 {selectedAdminValidCount} 个管理员等级
                {selectedAdminValidCount === 0 ? '（未选任何等级时将不对管理员开放）' : ''}
              </Text>
              <Space size={8}>
                <Button
                  type="link"
                  size="small"
                  onClick={() => setSelectedAdminIds(adminOptionList.map((item) => item.id))}
                  style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#722ed1' }}
                >
                  全选
                </Button>
                <Button
                  type="link"
                  size="small"
                  danger
                  onClick={() => setSelectedAdminIds([])}
                  style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                >
                  清除
                </Button>
              </Space>
            </div>
            {adminOptionList.map((item) => {
              const isSelected = selectedAdminIds.includes(item.id);
              return (
                <div
                  key={item.id}
                  style={{
                    padding: '10px 14px',
                    borderRadius: 6,
                    border: isSelected ? '1px solid rgba(114,46,209,0.35)' : itemBorder,
                    background: isSelected ? 'rgba(114,46,209,0.05)' : 'transparent',
                    marginBottom: 6,
                    cursor: 'pointer',
                    transition: 'all 0.15s',
                  }}
                  onClick={() =>
                    setSelectedAdminIds((prev) =>
                      prev.includes(item.id) ? prev.filter((id) => id !== item.id) : [...prev, item.id],
                    )
                  }
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <Checkbox checked={isSelected} />
                    <Text style={{ color: titleColor, fontSize: 13 }}>{item.name}</Text>
                    <Tag color="purple" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', borderRadius: 4 }}>
                      {item.isSuper ? '系统内置' : '管理员组'}
                    </Tag>
                    {item.description && (
                      <Text style={{ color: hintColor, fontSize: 12 }}>({item.description})</Text>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* 3. 普通用户等级使用权限（默认关闭） */}
      <div
        style={{
          background: cardBg,
          borderRadius: 8,
          border: cardBorder,
          padding: '20px',
          marginBottom: 20,
          opacity: draftEnabled ? 1 : 0.62,
          transition: 'opacity 0.15s',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
          <div>
            <Text strong style={{ color: titleColor, fontSize: 14 }}>
              普通用户等级使用权限
            </Text>
            <br />
            <Text style={{ color: subColor, fontSize: 12 }}>
              默认关闭；开启后，指定的普通用户等级也可在模型广场左侧菜单切换查看不同用户等级可见的模型与定价（未登录游客始终禁止）
            </Text>
          </div>
          {!draftEnabled && (
            <Tag color="default" style={{ margin: 0 }}>
              总开关已关闭
            </Tag>
          )}
        </div>
        <Divider style={{ borderColor: dividerColor, margin: '14px 0' }} />

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: userMode === 'none' ? '1px solid rgba(22,119,255,0.4)' : cardBorder,
            background: userMode === 'none' ? 'rgba(22,119,255,0.06)' : 'transparent',
            cursor: 'pointer',
            marginBottom: 8,
            transition: 'all 0.15s',
          }}
          onClick={() => setUserMode('none')}
        >
          <Checkbox checked={userMode === 'none'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>关闭普通用户使用（默认）</Text>
          </Checkbox>
          <Text style={{ color: hintColor, fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
            普通用户仅按自身所在用户等级浏览模型广场，不显示「浏览视角」切换菜单
          </Text>
        </div>

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: userMode === 'custom' ? '1px solid rgba(22,119,255,0.4)' : cardBorder,
            background: userMode === 'custom' ? 'rgba(22,119,255,0.06)' : 'transparent',
            cursor: 'pointer',
            marginBottom: 8,
            transition: 'all 0.15s',
          }}
          onClick={() => setUserMode('custom')}
        >
          <Checkbox checked={userMode === 'custom'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>仅指定普通用户等级开启</Text>
          </Checkbox>
          <Text style={{ color: hintColor, fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
            仅勾选的普通用户等级可在模型广场切换查看其他用户等级的模型与定价
          </Text>
        </div>

        <div
          style={{
            padding: '12px 16px',
            borderRadius: 6,
            border: userMode === 'all' ? '1px solid rgba(22,119,255,0.4)' : cardBorder,
            background: userMode === 'all' ? 'rgba(22,119,255,0.06)' : 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
          }}
          onClick={() => setUserMode('all')}
        >
          <Checkbox checked={userMode === 'all'}>
            <Text style={{ color: titleColor, fontSize: 13 }}>对所有普通用户等级开启</Text>
          </Checkbox>
          <Text style={{ color: hintColor, fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
            所有已登录且具备模型广场访问权限的普通用户等级均可切换预览不同用户等级视角
          </Text>
        </div>

        {userMode === 'custom' && (
          <div style={{ marginTop: 14 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
              <Text style={{ color: subColor, fontSize: 12 }}>
                已选择 {selectedUserValidCount} 个普通用户等级
                {selectedUserValidCount === 0 ? '（未选任何等级时将不对普通用户开放）' : ''}
              </Text>
              <Space size={8}>
                <Button
                  type="link"
                  size="small"
                  onClick={() => setSelectedUserTokens(levels.map((lv) => String(lv.id)))}
                  style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#1677ff' }}
                >
                  全选
                </Button>
                <Button
                  type="link"
                  size="small"
                  danger
                  onClick={() => setSelectedUserTokens([])}
                  style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                >
                  清除
                </Button>
              </Space>
            </div>
            {levels.map((lv) => {
              const lvIdStr = String(lv.id);
              const isSelected =
                selectedUserTokens.includes(lvIdStr) || selectedUserTokens.includes(lv.group_key);
              return (
                <div
                  key={lv.group_key}
                  style={{
                    padding: '10px 14px',
                    borderRadius: 6,
                    border: isSelected ? '1px solid rgba(22,119,255,0.3)' : itemBorder,
                    background: isSelected ? 'rgba(22,119,255,0.04)' : 'transparent',
                    marginBottom: 6,
                    cursor: 'pointer',
                    transition: 'all 0.15s',
                  }}
                  onClick={() =>
                    setSelectedUserTokens((prev) =>
                      prev.includes(lvIdStr) || prev.includes(lv.group_key)
                        ? prev.filter((k) => k !== lvIdStr && k !== lv.group_key)
                        : [...prev, lvIdStr],
                    )
                  }
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <Checkbox checked={isSelected} />
                    <Text style={{ color: titleColor, fontSize: 13 }}>
                      {lv.name}
                      <span style={{ color: subColor, fontSize: 12, marginLeft: 6 }}>
                        (ULID: {lvIdStr.padStart(4, '0')}
                        {lv.discount != null ? `，折扣倍率: ${lv.discount}` : ''})
                      </span>
                    </Text>
                  </div>
                </div>
              );
            })}
            {levels.length === 0 && (
              <Text style={{ color: hintColor, display: 'block', textAlign: 'center', padding: 16, fontSize: 13 }}>
                暂无用户等级，请先在「用户管理 → 用户等级」中创建
              </Text>
            )}
          </div>
        )}
      </div>

      {/* 保存按钮 */}
      <Button
        type="primary"
        icon={<SaveOutlined />}
        loading={saving}
        onClick={handleSaveClick}
      >
        保存广场用户视角配置
      </Button>
    </div>
  );
};

export default MarketplaceUserViewTab;
