import { useEffect, useState } from 'react';
import { Alert, Button, Card, Descriptions, Space, Tag } from 'antd';
import { Link, Navigate } from 'react-router-dom';
import { artsPaymentLabel } from '../../constants/paymentChannels';
import request from '../../utils/request';

interface Order {
  merchant_order_no: string;
  platform_order_no?: string;
  payment_id?: string;
  antom_payment_id?: string;
  coupon_order_no?: string;
  channel?: string;
  principal: number;
  amount: number;
  currency: string;
  status: string;
  query_error?: string;
}

const labels: Record<string, string> = {
  pending: '待支付确认', paid: '已支付', closed: '已关闭', cancelled: '已取消', third_party_paid: '已收款，待财务复核',
};

export default function ArtsRechargeOrder({ number }: { number: string }) {
  const [order, setOrder] = useState<Order>();
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  const url = '/finance/pay/artsapi/' + encodeURIComponent(number);

  useEffect(() => {
    const controller = new AbortController();
    let timer: number;
    const refresh = async () => {
      setLoading(true);
      try {
        const result = await request.get<never, Order>(url, { signal: controller.signal });
        if (controller.signal.aborted) return;
        setOrder(result);
        setFailed(false);
        if (result.status === 'pending') timer = window.setTimeout(refresh, 10000);
      } catch {
        if (!controller.signal.aborted) setFailed(true);
      } finally {
        if (!controller.signal.aborted) setLoading(false);
      }
    };
    void refresh();
    return () => { controller.abort(); window.clearTimeout(timer); };
  }, [url, revision]);

  const couponPath = order?.coupon_order_no && '/orders/' + encodeURIComponent(order.coupon_order_no);
  if (couponPath && order && ['paid', 'closed', 'cancelled'].includes(order.status)) {
    return <Navigate replace to={couponPath} />;
  }
  return <Card title={order ? (couponPath ? 'ArtsAPI 卡券支付' : 'ArtsAPI 充值订单') : 'ArtsAPI 支付订单'}
    extra={<Tag>{order ? labels[order.status] || order.status : failed ? '查询失败' : '查询中'}</Tag>}>
    {(failed || order?.query_error) && <Alert type="warning" title={failed ? '查询失败，请刷新结果' : order?.query_error} />}
    <Descriptions column={1} items={[
      { key: 'order', label: '商户单号', children: number },
      { key: 'platform', label: '平台单号', children: order?.platform_order_no || '待同步' },
      { key: 'channel', label: '收款渠道', children: order ? artsPaymentLabel(order.channel) : '待查询' },
      { key: 'payment', label: '渠道交易号', children: order?.payment_id || order?.antom_payment_id || '待确认' },
      { key: 'amount', label: '渠道应付', children: order && order.amount + ' ' + order.currency },
      ...(order && !couponPath ? [{ key: 'credit', label: '本站充值本金', children: order.principal }] : []),
    ]} />
    <Space wrap>
      <Button loading={loading} onClick={() => setRevision(n => n + 1)}>刷新结果</Button>
      {couponPath && <Link to={couponPath}>查看原卡券订单</Link>}
      {order?.status === 'pending' && <Button type="primary" onClick={async () => {
        try {
          const res = await request.post<never, { checkout_url: string }>(url);
          window.location.assign(res.checkout_url);
        } catch {
          setRevision(n => n + 1);
        }
      }}>继续支付原订单</Button>}
    </Space>
  </Card>;
}
