/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { Tag, Tooltip } from 'antd';
import type { UserLevel } from '../../../types';

export const MP_GUEST_LEVEL_ID = -1;
export const MP_GUEST_LEVEL_NAME = '未登录游客';
export const MP_SUPER_ADMIN_LEVEL_ID = -2;
export const MP_SUPER_ADMIN_LEVEL_NAME = '超级管理员';
const MP_ADMIN_GROUP_LEVEL_BASE = -1000;

export const encodeMpAdminGroupLevelId = (adminGroupId: number): number =>
  MP_ADMIN_GROUP_LEVEL_BASE - Number(adminGroupId);

export const normalizeMpLevelId = (v: number | string): number | string =>
  typeof v === 'string' && /^-?\d+$/.test(v) && Number.isSafeInteger(Number(v)) ? Number(v) : v;

export const resolveMpOpenAllLevelIds = (
  adminOpenAll?: boolean,
  openAllLevelIds?: (number | string)[] | null,
  adminGroups: { id: number; name: string }[] = [],
): (number | string)[] => {
  if (Array.isArray(openAllLevelIds)) {
    return openAllLevelIds.map(normalizeMpLevelId);
  }
  if (adminOpenAll === false) return [];
  return [
    MP_SUPER_ADMIN_LEVEL_ID,
    ...adminGroups.map((g) => encodeMpAdminGroupLevelId(g.id)),
  ];
};

const checkMpModelLevelVisible = (params: {
  levelVal: number | string;
  isMpEnabled: boolean;
  levelMode: 'include' | 'exclude';
  configuredIdSet: Set<string>;
  isModelDisabled?: boolean;
}): boolean => {
  const {
    levelVal,
    isMpEnabled,
    levelMode,
    configuredIdSet,
    isModelDisabled = false,
  } = params;

  // 模型状态为禁用时，模型广场均不显示
  if (isModelDisabled) {
    return false;
  }

  const key = String(normalizeMpLevelId(levelVal));
  if (!isMpEnabled) {
    return configuredIdSet.has(key);
  }
  if (configuredIdSet.size === 0) {
    return true;
  }
  if (levelMode === 'include') {
    return configuredIdSet.has(key);
  }
  return !configuredIdSet.has(key);
};

interface MpLevelSelectCellProps {
  record: any;
  levels: UserLevel[];
  adminGroups?: { id: number; name: string; description?: string }[];
  _isLight: boolean;
  showInactiveWarning?: boolean;
}

export const MpLevelSelectCell: React.FC<MpLevelSelectCellProps> = React.memo(
  ({
    record,
    levels,
    adminGroups = [],
    _isLight,
    showInactiveWarning,
  }) => {
    const { t: tr } = useTranslation('playground_2026');
    const isMpEnabled = !!record.mp_enabled;
    const rawLevelMode: 'include' | 'exclude' =
      record.mp_level_mode === 'include' ? 'include' : 'exclude';
    const isModelDisabled = Boolean(showInactiveWarning && Number(record.is_active) !== 1);
    const guestLevelName = tr('admin_mp_guest_level', MP_GUEST_LEVEL_NAME);
    const superAdminLevelName = tr('admin_mp_super_admin_level', MP_SUPER_ADMIN_LEVEL_NAME);

    const validLevelIdSet = useMemo(() => {
      const set = new Set<string>([
        String(MP_GUEST_LEVEL_ID),
        String(MP_SUPER_ADMIN_LEVEL_ID),
      ]);
      adminGroups.forEach((ag) => set.add(String(encodeMpAdminGroupLevelId(ag.id))));
      levels.forEach((lv) => set.add(String(lv.id)));
      return set;
    }, [adminGroups, levels]);

    const configuredIdSet = useMemo(() => {
      const set = new Set<string>();
      for (const id of record.mp_level_ids || []) {
        const norm = String(normalizeMpLevelId(id));
        if (validLevelIdSet.has(norm)) {
          set.add(norm);
        }
      }
      return set;
    }, [record.mp_level_ids, validLevelIdSet]);

    const userLevelOptions = useMemo(
      () => [
        { label: guestLevelName, value: MP_GUEST_LEVEL_ID, isGuest: true },
        ...levels.map((lv) => ({ label: lv.name, value: lv.id, isGuest: false })),
      ],
      [guestLevelName, levels],
    );

    const adminLevelOptions = useMemo(
      () => [
        { label: superAdminLevelName, value: MP_SUPER_ADMIN_LEVEL_ID, isSuperAdmin: true },
        ...adminGroups.map((ag) => ({
          label: ag.name,
          value: encodeMpAdminGroupLevelId(ag.id),
          isSuperAdmin: false,
        })),
      ],
      [superAdminLevelName, adminGroups],
    );

    const userStatuses = useMemo(
      () =>
        userLevelOptions.map((item) => ({
          ...item,
          visible: checkMpModelLevelVisible({
            levelVal: item.value,
            isMpEnabled,
            levelMode: rawLevelMode,
            configuredIdSet,
            isModelDisabled,
          }),
        })),
      [
        userLevelOptions,
        isMpEnabled,
        rawLevelMode,
        configuredIdSet,
        isModelDisabled,
      ],
    );

    const adminStatuses = useMemo(
      () =>
        adminLevelOptions.map((item) => ({
          ...item,
          visible: checkMpModelLevelVisible({
            levelVal: item.value,
            isMpEnabled,
            levelMode: rawLevelMode,
            configuredIdSet,
            isModelDisabled,
          }),
        })),
      [
        adminLevelOptions,
        isMpEnabled,
        rawLevelMode,
        configuredIdSet,
        isModelDisabled,
      ],
    );

    const allStatuses = useMemo(
      () => [...userStatuses, ...adminStatuses],
      [userStatuses, adminStatuses],
    );

    const visibleItems = useMemo(
      () => allStatuses.filter((s) => s.visible),
      [allStatuses],
    );

    const visibleUserCount = userStatuses.filter((s) => s.visible).length;
    const visibleAdminCount = adminStatuses.filter((s) => s.visible).length;
    const hiddenUserCount = userStatuses.length - visibleUserCount;
    const hiddenAdminCount = adminStatuses.length - visibleAdminCount;

    const isFullyClosed = visibleItems.length === 0;
    const isAllUserVisible = userStatuses.length > 0 && visibleUserCount === userStatuses.length;
    const isNoUserVisible = visibleUserCount === 0;
    const isAllAdminVisible = adminStatuses.length > 0 && visibleAdminCount === adminStatuses.length;
    const isNoAdminVisible = visibleAdminCount === 0;
    const isExcludeMode = isMpEnabled && rawLevelMode !== 'include' && configuredIdSet.size > 0;

    const tooltipContent = (
      <div style={{ maxWidth: 360, padding: '2px 0', display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div>
          <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 5, color: 'rgba(255,255,255,0.95)' }}>
            {!isAllUserVisible && !isNoUserVisible && isExcludeMode
              ? `普通用户等级（不展示 ${hiddenUserCount}/${userStatuses.length}）：`
              : `普通用户等级（展示 ${visibleUserCount}/${userStatuses.length}）：`}
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {isAllUserVisible ? (
              <Tag
                color="success"
                style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
              >
                全部展示
              </Tag>
            ) : isNoUserVisible ? (
              <Tag
                color="default"
                style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
              >
                不展示
              </Tag>
            ) : isExcludeMode ? (
              userStatuses
                .filter((item) => !item.visible)
                .map((item) => (
                  <Tag
                    key={String(item.value)}
                    color="warning"
                    style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                  >
                    {item.label}：不展示
                  </Tag>
                ))
            ) : (
              userStatuses
                .filter((item) => item.visible)
                .map((item) => (
                  <Tag
                    key={String(item.value)}
                    color="success"
                    style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                  >
                    {item.label}：展示
                  </Tag>
                ))
            )}
          </div>
        </div>
        {adminStatuses.length > 0 && (
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 5, color: 'rgba(255,255,255,0.95)' }}>
              {!isAllAdminVisible && !isNoAdminVisible && isExcludeMode
                ? `管理员等级（不展示 ${hiddenAdminCount}/${adminStatuses.length}）：`
                : `管理员等级（展示 ${visibleAdminCount}/${adminStatuses.length}）：`}
            </div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
              {isAllAdminVisible ? (
                <Tag
                  color="purple"
                  style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                >
                  全部展示
                </Tag>
              ) : isNoAdminVisible ? (
                <Tag
                  color="default"
                  style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                >
                  不展示
                </Tag>
              ) : isExcludeMode ? (
                adminStatuses
                  .filter((item) => !item.visible)
                  .map((item) => (
                    <Tag
                      key={String(item.value)}
                      color="warning"
                      style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                    >
                      {item.label}：不展示
                    </Tag>
                  ))
              ) : (
                adminStatuses
                  .filter((item) => item.visible)
                  .map((item) => (
                    <Tag
                      key={String(item.value)}
                      color="purple"
                      style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px', borderRadius: 4 }}
                    >
                      {item.label}：展示
                    </Tag>
                  ))
              )}
            </div>
          </div>
        )}
      </div>
    );

    return (
      <Tooltip title={tooltipContent} placement="topLeft">
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 4,
            opacity: isModelDisabled ? 0.55 : 1,
          }}
        >
          {/* 第一行：是否在模型广场展示（全部等级展示 / 全部等级不展示 / 指定等级展示 / 指定等级不展示 / 不展示） */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            {isModelDisabled ? (
              <Tag color="default" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                不展示（模型已禁用）
              </Tag>
            ) : !isMpEnabled && configuredIdSet.size === 0 ? (
              <Tag color="default" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                不展示
              </Tag>
            ) : isMpEnabled && rawLevelMode !== 'include' && configuredIdSet.size >= allStatuses.length && allStatuses.length > 0 ? (
              <Tag color="warning" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                全部等级不展示
              </Tag>
            ) : isFullyClosed ? (
              <Tag color="default" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                不展示
              </Tag>
            ) : isMpEnabled && configuredIdSet.size === 0 ? (
              <Tag color="success" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                全部等级展示
              </Tag>
            ) : !isMpEnabled || rawLevelMode === 'include' ? (
              <Tag color="processing" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                指定等级展示
              </Tag>
            ) : (
              <Tag color="warning" style={{ margin: 0, borderRadius: 4, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                指定等级不展示
              </Tag>
            )}
          </div>

          {/* 第二行：哪些分组等级展示的信息 */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', fontSize: 11, color: _isLight ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.55)' }}>
            <span>
              普通用户：
              {isAllUserVisible
                ? '全部展示'
                : isNoUserVisible
                  ? '不展示'
                  : isExcludeMode
                    ? `不展示 ${hiddenUserCount}/${userStatuses.length}`
                    : `展示 ${visibleUserCount}/${userStatuses.length}`}
            </span>
            <span>·</span>
            <span>
              管理员：
              {isAllAdminVisible
                ? '全部展示'
                : isNoAdminVisible
                  ? '不展示'
                  : isExcludeMode
                    ? `不展示 ${hiddenAdminCount}/${adminStatuses.length}`
                    : `展示 ${visibleAdminCount}/${adminStatuses.length}`}
            </span>
          </div>
        </div>
      </Tooltip>
    );
  },
);
