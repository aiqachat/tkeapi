/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import type { ModelTrend30dResponse } from '../../types';
import ModelDistribution30d from './ModelDistribution30d';
import { fetchModelTrend, peekModelTrend } from './modelTrendCache';

const ModelDistribution30dPage: React.FC = () => {
  const navigate = useNavigate();
  const location = useLocation();
  const user = useAuthStore((s) => s.user);
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '$';

  const firstSegment = location.pathname.split('/')[1] || '';
  const isUserDashboard = firstSegment === 'dashboard';
  const useUserScopeParam = isUserDashboard && user?.role === 'admin';
  const backTo = isUserDashboard ? '/dashboard' : `/${firstSegment}/dashboard`;

  const [data, setData] = useState<ModelTrend30dResponse | null>(() =>
    peekModelTrend(30, useUserScopeParam),
  );
  const [loading, setLoading] = useState<boolean>(() => !peekModelTrend(30, useUserScopeParam));

  useEffect(() => {
    let cancelled = false;
    const cached = peekModelTrend(30, useUserScopeParam);
    if (cached) {
      setData(cached);
      setLoading(false);
      return undefined;
    }
    setLoading(true);
    fetchModelTrend(30, useUserScopeParam)
      .then((res) => {
        if (!cancelled) setData(res);
      })
      .catch((e) => {
        console.error(e);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [useUserScopeParam, user?.id, user?.current_team_id]);

  return (
    <ModelDistribution30d
      data={data}
      loading={loading}
      currencySymbol={currencySymbol}
      onBack={() => navigate(backTo)}
      userScope={useUserScopeParam}
    />
  );
};

export default ModelDistribution30dPage;
