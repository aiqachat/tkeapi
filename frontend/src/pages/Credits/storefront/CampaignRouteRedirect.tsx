/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect } from 'react';
import { useNavigate, useLocation, useParams } from 'react-router-dom';
import request from '../../../utils/request';
import {
  couponCampaignPath,
  getRememberedCampaignRouteKey,
  offerReturnFromState,
  rememberedOfferReturn,
  resolveRememberedCampaignId,
} from './path';
import '../credits.css';

const CampaignRouteRedirect: React.FC = () => {
  const { campaignId } = useParams<{ campaignId: string }>();
  const navigate = useNavigate();
  const location = useLocation();

  useEffect(() => {
    let dead = false;
    const fallbackId = resolveRememberedCampaignId(campaignId);
    const fetchCampaign = fallbackId && fallbackId !== campaignId
      ? (request.get(`/plugins/marketing_membership/storefront/${campaignId}`, { skipErrorHandler: true } as any) as Promise<{ id: number; route_key?: string; template_key?: string }>)
          .catch(() => request.get(`/plugins/marketing_membership/storefront/${fallbackId}`) as Promise<{ id: number; route_key?: string; template_key?: string }>)
      : (request.get(`/plugins/marketing_membership/storefront/${campaignId}`) as Promise<{ id: number; route_key?: string; template_key?: string }>);
    fetchCampaign
      .then((res) => {
        if (dead) return;
        const from = offerReturnFromState(location.state) || rememberedOfferReturn();
        const nextRouteKey =
          res.route_key ||
          (campaignId && !/^\d+$/.test(campaignId) ? campaignId : '') ||
          getRememberedCampaignRouteKey(res.id) ||
          res.id ||
          campaignId ||
          '';
        navigate(couponCampaignPath(res.template_key, nextRouteKey), {
          replace: true,
          state: from ? { from } : undefined,
        });
      })
      .catch(() => {
        if (!dead) {
          navigate('/dashboard', { replace: true });
        }
      });
    return () => {
      dead = true;
    };
  }, [campaignId, location.state, navigate]);

  return null;
};

export default CampaignRouteRedirect;
