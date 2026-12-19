/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { Button } from 'antd';
import { ArrowLeftOutlined, ReloadOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import dayjs, { type Dayjs } from 'dayjs';
import useSettingsStore from '../../store/settings';
import { adminRequest } from '../../utils/request';
import { ReferralModelUsage } from '../../plugins-registry';

const UserModelUsage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '￥';
  const adminPath = settings?.site?.admin_path || localStorage.getItem('tokensbyte_admin_path') || 'admin1688';
  const focusUserId = searchParams.get('user_id') || '';
  const start = searchParams.get('start') || '';
  const end = searchParams.get('end') || '';
  const [reloadToken, setReloadToken] = useState(0);
  const initialRange = useMemo((): [Dayjs, Dayjs] | undefined => {
    if (!start || !end) return undefined;
    const nextStart = dayjs(start);
    const nextEnd = dayjs(end);
    if (!nextStart.isValid() || !nextEnd.isValid()) return undefined;
    return [nextStart, nextEnd];
  }, [start, end]);

  return (
    <div>
      <div className="mb-4 flex items-center justify-between gap-3">
        <Button icon={<ArrowLeftOutlined />} onClick={() => navigate(`/${adminPath}/users/analytics`)}>
          {t('user_analytics.model_usage_back', '返回用户数据分析')}
        </Button>
        <Button icon={<ReloadOutlined />} onClick={() => setReloadToken((n) => n + 1)}>
          {t('common.refresh', '刷新')}
        </Button>
      </div>
      <React.Suspense fallback={null}>
        <ReferralModelUsage
          currencySymbol={currencySymbol}
          reloadToken={reloadToken}
          focusUserId={focusUserId}
          initialRange={initialRange}
          httpClient={adminRequest}
          usagePath="/users/analytics/model-usage"
          searchPath="/users/analytics/model-usage/search"
          recentKey="tb-admin-user-model-usage-recent"
          embedUserRank
          copy={{
            title: t('user_analytics.model_usage', '用户模型消费'),
            subtitle: t(
              'user_analytics.model_usage_desc',
              '金额是已完成的个人调用消费，含系统余额、赠送余额和卡券抵扣，不含团队空间。',
            ),
            searchMiss: t('user_analytics.model_usage_search_miss', '没有匹配的用户'),
            trendAllTitle: t('user_analytics.model_usage_trend_all', '用户调用趋势'),
            exportPrefix: t('user_analytics.model_usage', '用户模型消费'),
          }}
        />
      </React.Suspense>
    </div>
  );
};

export default UserModelUsage;
