import { useEffect, useState } from 'react';
import axios from 'axios';
import request from '../../../utils/request';
import useAuthStore from '../../../store/auth';
import { fetchMarketplaceLiveQuotes } from '../ModelMarketplace/liveQuoteTrend';
import type { projectMarketOverview } from './quotes';

type Payload = Parameters<typeof projectMarketOverview>[0];

/** Refresh only while visible, and never run overlapping requests for the same viewer. */
export default function useOverview() {
  const [data, setData] = useState<Payload | null>(null);
  const [error, setError] = useState(0);
  const [attempt, setAttempt] = useState(0);
  const viewer = useAuthStore(s => s.token);
  useEffect(() => {
    setData(null);
    const controller = new AbortController();
    let busy = false;
    const refresh = async () => {
      if (document.hidden || busy) return;
      busy = true;
      try {
        const config = { signal: controller.signal, skipErrorHandler: true };
        const result = await request.get<unknown, Payload>('/model-market-home/overview', config);
        if (controller.signal.aborted) return;
        setData(result);
        setError(0);
        // 先展示当前报价。商户独立报价、规划模型及不可见的目录均不使用平台走势图。
        if (result.marketplace_status === 'available' && result.models.some(model =>
          model.base_global_discount === undefined && result.current_discounts[String(model.id)] != null)) {
          // 广场走势读取失败时保留本次概览，下一次可见刷新重新取数。
          const liveQuotes = await fetchMarketplaceLiveQuotes(controller.signal).catch(() => undefined);
          if (liveQuotes && !controller.signal.aborted) setData({ ...result, liveQuotes });
        }
      } catch (err) {
        if (!controller.signal.aborted) {
          const status = axios.isAxiosError(err) ? err.response?.status : 0;
          if (status === 401 || status === 403 || status === 404) setData(null);
          setError(status || 503);
        }
      } finally {
        busy = false;
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, 60_000);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      controller.abort();
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', refresh);
    };
  }, [attempt, viewer]);
  return { data, error, retry: () => setAttempt(n => n + 1) };
}
