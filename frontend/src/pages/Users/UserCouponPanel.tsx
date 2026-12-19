import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Button, DatePicker, Descriptions, Input, InputNumber, Modal, Popconfirm, Radio, Select, Space, Table, Tag, Tooltip, Typography, App } from 'antd';
import { EditOutlined, EyeOutlined, PayCircleOutlined, RollbackOutlined, StopOutlined } from '@ant-design/icons';
import dayjs, { type Dayjs } from 'dayjs';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../utils/request';
import useSettingsStore from '../../store/settings';
import { formatApiDateTime, parseApiTimeAsUtc } from '../../utils/timedisplay';

type CouponRow = {
  source: 'purchase' | 'redeem' | 'balance' | 'playground_space';
  voucher_type?: 'amount' | 'count' | string;
  offer_kind?: string;
  id: number;
  order_id: number | null;
  order_no?: string;
  price_paid?: number | null;
  name: string;
  face_value: number;
  worth_value?: number;
  credit_discount?: number;
  model_discounts?: Record<string, number>;
  total_unlimited?: number;
  model_counts?: Record<string, number>;
  model_remaining?: Record<string, number>;
  system_amount?: number;
  gift_amount?: number;
  remaining: number;
  models: string[];
  expires_at?: string | null;
  status: string;
  created_at?: string | null;
  pay_method: string;
  code: string;
  voidable: boolean;
  redemption_id?: number | null;
  log_id?: number | null;
  space_mb?: number;
};

type RefundMode =
  | 'pro_rata_price'
  | 'full_price'
  | 'deduct_used_price'
  | 'pro_rata_time'
  | 'remaining_face'
  | 'full_face'
  | 'custom';

function fmtNum(val: number): number {
  return Number(Number(val || 0).toFixed(6));
}

type PlanOption = {
  id: number;
  name: string;
  offer_kind?: string;
  price_month?: number | null;
  price_quarter?: number | null;
  price_year?: number | null;
};

function grantCycles(t: (key: string) => string, plan?: PlanOption) {
  if (!plan || plan.offer_kind !== 'subscription') return [];
  const items: { value: string; label: string }[] = [];
  if (plan.price_month != null) items.push({ value: 'month', label: t('redemptions.ucp_cycle_month') });
  if (plan.price_quarter != null) items.push({ value: 'quarter', label: t('redemptions.ucp_cycle_quarter') });
  if (plan.price_year != null) items.push({ value: 'year', label: t('redemptions.ucp_cycle_year') });
  return items;
}

const STATUS_KEY: Record<string, string> = {
  active: 'redemptions.ucp_status_active',
  exhausted: 'redemptions.ucp_status_exhausted',
  expired: 'redemptions.ucp_status_expired',
  voided: 'redemptions.ucp_status_voided',
  credited: 'redemptions.ucp_status_credited',
  returned: 'redemptions.ucp_status_returned',
};

function errText(err: any, fallback: string) {
  return err?.response?.data?.error?.message || err?.message || fallback;
}

export default function UserCouponPanel({
  userId,
  readOnly = false,
}: {
  userId: string;
  readOnly?: boolean;
}) {
  const { t } = useTranslation();
  const { message } = App.useApp();
  const { settings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '¥';
  const [loading, setLoading] = useState(false);
  const [rows, setRows] = useState<CouponRow[]>([]);
  const [plans, setPlans] = useState<PlanOption[]>([]);
  const [grantOpen, setGrantOpen] = useState(false);
  const [planId, setPlanId] = useState<number | null>(null);
  const [grantCycle, setGrantCycle] = useState('');
  const [granting, setGranting] = useState(false);
  const [redeemOpen, setRedeemOpen] = useState(false);
  const [code, setCode] = useState('');
  const [redeeming, setRedeeming] = useState(false);
  const [detail, setDetail] = useState<CouponRow | null>(null);
  const [refundTarget, setRefundTarget] = useState<CouponRow | null>(null);
  const [refundMode, setRefundMode] = useState<RefundMode>('full_price');
  const [refundCustomAmount, setRefundCustomAmount] = useState<number | null>(null);
  const [refundWallet, setRefundWallet] = useState<'system' | 'gift'>('system');
  const [refundSubmitting, setRefundSubmitting] = useState(false);
  const [expiryTarget, setExpiryTarget] = useState<CouponRow | null>(null);
  const [expiryMode, setExpiryMode] = useState<'permanent' | 'custom'>('custom');
  const [expiryDate, setExpiryDate] = useState<Dayjs | null>(null);
  const [expirySubmitting, setExpirySubmitting] = useState(false);

  const load = useCallback(async () => {
    if (!userId) return;
    setLoading(true);
    try {
      const res = (await request.get(`/plugins/marketing_membership/admin/users/${encodeURIComponent(userId)}/coupons`)) as {
        coupons?: CouponRow[];
        plans?: PlanOption[];
      };
      const coupons = res.coupons || [];
      coupons.sort((a, b) => String(b.created_at || '').localeCompare(String(a.created_at || '')));
      setRows(coupons);
      setPlans(res.plans || []);
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_load_failed')));
    } finally {
      setLoading(false);
    }
  }, [userId, message, t]);

  useEffect(() => {
    load();
  }, [load]);

  const voidRow = async (row: CouponRow) => {
    try {
      if (row.source === 'redeem') {
        await request.post(`/plugins/marketing_membership/admin/vouchers/${row.id}/void`);
      } else if (row.order_id) {
        await request.post(`/plugins/marketing_membership/admin/orders/${row.order_id}/void`);
      }
      message.success(t('redemptions.ucp_void_success'));
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_void_failed')));
    }
  };

  const grant = async () => {
    if (!planId) {
      message.warning(t('redemptions.ucp_select_plan_warning'));
      return;
    }
    setGranting(true);
    try {
      const plan = plans.find((item) => item.id === planId);
      const cycles = grantCycles(t, plan);
      await request.post(`/plugins/marketing_membership/admin/users/${encodeURIComponent(userId)}/grant`, {
        plan_id: planId,
        billing_cycle: cycles.length ? (grantCycle || cycles[0].value) : '',
      });
      message.success(t('redemptions.ucp_grant_success'));
      setGrantOpen(false);
      setPlanId(null);
      setGrantCycle('');
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_grant_failed')));
    } finally {
      setGranting(false);
    }
  };

  const revokeSpace = async (row: CouponRow) => {
    if (!row.redemption_id) return;
    try {
      await request.post(
        `/redemptions/${row.redemption_id}/revoke-space`,
        row.log_id ? { log_id: row.log_id } : undefined,
      );
      message.success(t('redemptions.ucp_revoke_space_success'));
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_revoke_space_failed')));
    }
  };

  const refundBalance = async (row: CouponRow) => {
    if (!row.redemption_id) return;
    try {
      await request.post(
        `/redemptions/${row.redemption_id}/refund-balance`,
        row.log_id ? { log_id: row.log_id } : undefined,
      );
      message.success(t('redemptions.ucp_refund_balance_success'));
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_refund_balance_failed')));
    }
  };

  const redeem = async () => {
    const next = code.trim();
    if (!next) {
      message.warning(t('redemptions.ucp_enter_code_warning'));
      return;
    }
    setRedeeming(true);
    try {
      await request.post(`/plugins/marketing_membership/admin/users/${encodeURIComponent(userId)}/redeem`, { code: next });
      message.success(t('redemptions.ucp_redeem_for_user_success'));
      setRedeemOpen(false);
      setCode('');
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_redeem_failed')));
    } finally {
      setRedeeming(false);
    }
  };

  const grantPlan = plans.find((plan) => plan.id === planId);
  const cycles = grantCycles(t, grantPlan);

  const openRefundModal = (row: CouponRow) => {
    const pricePaid = fmtNum(Number(row.price_paid || 0));
    const faceValue = fmtNum(Number(row.face_value || 0));
    const remaining = fmtNum(Math.max(Number(row.remaining || 0), 0));
    let defaultMode: RefundMode = 'custom';
    let defaultCustom: number | null = null;
    if (row.source === 'purchase' && pricePaid > 0) {
      if (faceValue > 0 && remaining > 0 && remaining < faceValue) {
        defaultMode = 'pro_rata_price';
      } else {
        defaultMode = 'full_price';
      }
      defaultCustom = pricePaid;
    } else if (remaining > 0) {
      defaultMode = 'remaining_face';
      defaultCustom = remaining;
    } else if (faceValue > 0) {
      defaultMode = 'full_face';
      defaultCustom = faceValue;
    }
    setRefundTarget(row);
    setRefundMode(defaultMode);
    setRefundCustomAmount(defaultCustom);
    setRefundWallet('system');
  };

  const refundCalc = useMemo(() => {
    if (!refundTarget) return null;
    const isPurchase = refundTarget.source === 'purchase';
    const pricePaid = fmtNum(Number(refundTarget.price_paid || 0));
    const faceValue = fmtNum(Number(refundTarget.face_value || 0));
    const remaining = fmtNum(Math.max(Number(refundTarget.remaining || 0), 0));
    const usedFace = fmtNum(Math.max(faceValue - remaining, 0));
    const faceRatio = faceValue > 0 ? Math.min(Math.max(remaining / faceValue, 0), 1) : 0;
    const facePct = Number((faceRatio * 100).toFixed(2));
    const proRataPrice = fmtNum(pricePaid * faceRatio);
    const deductUsedPrice = fmtNum(Math.max(pricePaid - usedFace, 0));

    let timeRatio = 0;
    let hasProRataTime = false;
    if (isPurchase && pricePaid > 0 && refundTarget.created_at && refundTarget.expires_at) {
      const startMs = new Date(refundTarget.created_at).getTime();
      const expMs = new Date(refundTarget.expires_at).getTime();
      const nowMs = Date.now();
      if (expMs > nowMs && expMs > startMs) {
        timeRatio = Math.min(Math.max((expMs - nowMs) / (expMs - startMs), 0), 1);
        hasProRataTime = true;
      }
    }
    const timePct = Number((timeRatio * 100).toFixed(2));
    const proRataTimePrice = fmtNum(pricePaid * timeRatio);

    let previewAmount = 0;
    switch (refundMode) {
      case 'pro_rata_price':
        previewAmount = proRataPrice;
        break;
      case 'full_price':
        previewAmount = pricePaid;
        break;
      case 'deduct_used_price':
        previewAmount = deductUsedPrice;
        break;
      case 'pro_rata_time':
        previewAmount = proRataTimePrice;
        break;
      case 'remaining_face':
        previewAmount = remaining;
        break;
      case 'full_face':
        previewAmount = faceValue;
        break;
      case 'custom':
        previewAmount = fmtNum(Number(refundCustomAmount || 0));
        break;
    }

    return {
      isPurchase,
      pricePaid,
      faceValue,
      remaining,
      usedFace,
      facePct,
      proRataPrice,
      deductUsedPrice,
      hasProRataTime,
      timePct,
      proRataTimePrice,
      previewAmount,
    };
  }, [refundTarget, refundMode, refundCustomAmount]);

  const submitRefundVoid = async () => {
    if (!refundTarget || !refundCalc) return;
    if (refundCalc.previewAmount <= 0) {
      message.warning(t('redemptions.ucp_refund_mode_custom_placeholder'));
      return;
    }
    setRefundSubmitting(true);
    try {
      const payload = {
        mode: refundMode,
        amount: refundMode === 'custom' ? refundCalc.previewAmount : undefined,
        wallet_type: refundWallet,
      };
      let res: { refund_amount?: number; wallet_type?: string } = {};
      if (refundTarget.source === 'redeem') {
        res = (await request.post(
          `/plugins/marketing_membership/admin/vouchers/${refundTarget.id}/refund-void`,
          payload,
        )) as { refund_amount?: number; wallet_type?: string };
      } else if (refundTarget.order_id) {
        res = (await request.post(
          `/plugins/marketing_membership/admin/orders/${refundTarget.order_id}/refund-void`,
          payload,
        )) as { refund_amount?: number; wallet_type?: string };
      }
      const actualAmt = fmtNum(Number(res?.refund_amount ?? refundCalc.previewAmount));
      const walletLabel =
        (res?.wallet_type || refundWallet) === 'gift'
          ? t('redemptions.ucp_refund_wallet_gift')
          : t('redemptions.ucp_refund_wallet_system');
      message.success(
        t('redemptions.ucp_refund_void_success', {
          amount: `${currencySymbol}${actualAmt}`,
          wallet: walletLabel,
        }),
      );
      setRefundTarget(null);
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_refund_void_failed')));
    } finally {
      setRefundSubmitting(false);
    }
  };

  const openEditExpiryModal = (row: CouponRow) => {
    setExpiryTarget(row);
    const parsed = parseApiTimeAsUtc(row.expires_at);
    if (parsed) {
      setExpiryMode('custom');
      setExpiryDate(dayjs(parsed));
    } else {
      setExpiryMode('permanent');
      setExpiryDate(dayjs().add(30, 'day'));
    }
  };

  const submitEditExpiry = async () => {
    if (!expiryTarget) return;
    if (expiryMode === 'custom' && (!expiryDate || !expiryDate.isValid())) {
      message.warning(t('redemptions.ucp_expiry_select_warning', { defaultValue: '请选择到期时间' }));
      return;
    }
    setExpirySubmitting(true);
    try {
      const nextIso = expiryMode === 'permanent' ? null : expiryDate!.toDate().toISOString();
      await request.post(
        `/plugins/marketing_membership/admin/users/${encodeURIComponent(userId)}/coupons/expiry`,
        {
          source: expiryTarget.source,
          id: expiryTarget.id,
          order_id: expiryTarget.order_id,
          expires_at: nextIso,
        },
      );
      message.success(t('redemptions.ucp_edit_expiry_success', { defaultValue: '已更新卡券有效期' }));
      setExpiryTarget(null);
      if (detail && detail.source === expiryTarget.source && detail.id === expiryTarget.id && detail.order_id === expiryTarget.order_id) {
        setDetail({ ...detail, expires_at: nextIso });
      }
      load();
    } catch (err: any) {
      message.error(errText(err, t('redemptions.ucp_edit_expiry_failed', { defaultValue: '修改有效期失败' })));
    } finally {
      setExpirySubmitting(false);
    }
  };

  return (
    <div>
      {!readOnly && (
        <>
          <Space style={{ marginBottom: 8 }}>
            <Button htmlType="button" type="primary" size="small" onClick={() => setGrantOpen(true)}>{t('redemptions.ucp_btn_grant')}</Button>
            <Button htmlType="button" size="small" onClick={() => setRedeemOpen(true)}>{t('redemptions.ucp_btn_redeem_for_user')}</Button>
          </Space>
          <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8, fontSize: 12, lineHeight: 1.4 }}>
            {t('redemptions.ucp_void_notice')}
          </Typography.Text>
        </>
      )}
      <Table
        size="small"
        rowKey={(row) => `${row.source}-${row.order_id || 0}-${row.id}-${row.code}-${row.created_at || ''}`}
        loading={loading}
        dataSource={rows}
        pagination={false}
        scroll={{ x: 1100 }}
        locale={{ emptyText: t('redemptions.ucp_empty') }}
        columns={[
          {
            title: `${t('redemptions.ucp_col_order_no')}/${t('redemptions.ucp_col_time')}`,
            width: 205,
            render: (_, row) => (
              <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 2 }}>
                <div>
                  {row.source === 'purchase' && row.order_no ? (
                    <Typography.Text copyable={{ text: row.order_no }} className="font-mono text-xs">
                      {row.order_no}
                    </Typography.Text>
                  ) : (
                    <Typography.Text type="secondary" className="text-xs">—</Typography.Text>
                  )}
                </div>
                <Typography.Text type="secondary" className="text-xs" style={{ whiteSpace: 'nowrap' }}>
                  {row.created_at ? formatApiDateTime(row.created_at) : '—'}
                </Typography.Text>
              </div>
            ),
          },
          {
            title: t('redemptions.ucp_col_name'),
            dataIndex: 'name',
            width: 170,
            ellipsis: true,
          },
          {
            title: `${t('redemptions.status')}/${t('redemptions.ucp_col_type')}`,
            width: 125,
            render: (_, row) => {
              const status = row.status;
              const statusTag = (
                <Tag
                  color={status === 'active' ? 'success' : status === 'voided' ? 'error' : status === 'credited' ? 'orange' : 'default'}
                  style={{ margin: 0, width: 'fit-content' }}
                >
                  {STATUS_KEY[status] ? t(STATUS_KEY[status]) : status}
                </Tag>
              );
              let typeTag: ReactNode;
              if (row.source === 'balance') {
                typeTag = <Tag color="orange" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_balance')}</Tag>;
              } else if (row.source === 'playground_space') {
                typeTag = <Tag color="geekblue" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_space')}</Tag>;
              } else if (row.source === 'redeem') {
                typeTag = row.voucher_type === 'count'
                  ? <Tag color="magenta" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_model_voucher_count')}</Tag>
                  : <Tag color="cyan" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_model_voucher')}</Tag>;
              } else if (row.offer_kind === 'subscription') {
                typeTag = <Tag color="blue" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_subscription')}</Tag>;
              } else {
                typeTag = <Tag color="purple" style={{ margin: 0, width: 'fit-content' }}>{t('redemptions.ucp_type_pack')}</Tag>;
              }
              return (
                <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 4 }}>
                  {statusTag}
                  {typeTag}
                </div>
              );
            },
          },
          {
            title: `${t('redemptions.ucp_col_price_paid')}/${t('redemptions.ucp_col_value_remaining')}`,
            width: 175,
            render: (_, row) => {
              const priceNode =
                row.source === 'purchase' ? (
                  <Space size={4} wrap={false}>
                    <Typography.Text className="font-mono text-xs">
                      {currencySymbol}{fmtNum(Number(row.price_paid || 0))}
                    </Typography.Text>
                    {row.pay_method === 'admin' && (
                      <Tag style={{ margin: 0, fontSize: 11, lineHeight: '16px', paddingInline: 4 }}>
                        {t('redemptions.ucp_source_admin')}
                      </Tag>
                    )}
                  </Space>
                ) : (
                  <Typography.Text type="secondary" className="text-xs">—</Typography.Text>
                );

              let remainText = '—';
              if (row.source === 'balance') {
                const sys = Number(row.system_amount || 0);
                const gift = Number(row.gift_amount || 0);
                if (gift > 0) {
                  remainText = sys > 0
                    ? t('redemptions.ucp_sys_gift_short', { total: row.face_value, sys, gift })
                    : t('redemptions.ucp_gift_only_short', { total: row.face_value });
                } else {
                  remainText = String(row.face_value);
                }
              } else if (row.source === 'playground_space') {
                remainText = `${row.space_mb || 0} MB`;
              } else if (row.voucher_type === 'count') {
                const base = `${Math.round(Number(row.remaining || 0))} / ${Math.round(Number(row.face_value || 0))} ${t('redemptions.times_unit')}`;
                remainText = row.total_unlimited === 1
                  ? `${base} (${t('redemptions.unlimited_total_short', { defaultValue: '独立计次' })})`
                  : base;
              } else if (row.face_value > 0) {
                const worth = Number(row.worth_value || 0);
                remainText = worth > row.face_value
                  ? t('redemptions.ucp_remaining_worth', { remaining: row.remaining, face: row.face_value, worth })
                  : `${row.remaining} / ${row.face_value}`;
              }

              return (
                <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 2 }}>
                  <div>{priceNode}</div>
                  <div className="text-xs">{remainText}</div>
                </div>
              );
            },
          },
          {
            title: t('redemptions.code'),
            width: 165,
            render: (_, row) => row.code ? (
              <Typography.Text copyable={{ text: row.code }} className="font-mono text-xs">{row.code}</Typography.Text>
            ) : '—',
          },
          {
            title: t('redemptions.ucp_col_expires'),
            width: 165,
            render: (_, row) => {
              if (row.source === 'balance') return '—';
              return row.expires_at ? formatApiDateTime(row.expires_at) : t('redemptions.ucp_long_term');
            },
          },
          {
            title: t('common.actions'),
            width: 140,
            fixed: 'right' as const,
            render: (_, row) => (
              <Space size={0}>
                <Tooltip title={t('redemptions.ucp_detail_tooltip')}>
                  <Button htmlType="button" type="text" size="small" icon={<EyeOutlined />} onClick={() => setDetail(row)} />
                </Tooltip>
                {!readOnly && row.source !== 'balance' && row.status !== 'voided' && row.status !== 'returned' ? (
                  <Tooltip title={t('redemptions.ucp_edit_expiry_tooltip', { defaultValue: '修改有效期' })}>
                    <Button
                      htmlType="button"
                      type="text"
                      size="small"
                      icon={<EditOutlined />}
                      onClick={() => openEditExpiryModal(row)}
                    />
                  </Tooltip>
                ) : null}
                {!readOnly && row.source === 'playground_space' && row.status === 'active' && row.redemption_id ? (
                  <Popconfirm
                    placement="topRight"
                    title={t('redemptions.ucp_pop_revoke_space_title')}
                    description={(
                      <span style={{ display: 'block', width: 220, whiteSpace: 'normal' }}>
                        {t('redemptions.ucp_pop_revoke_space_desc')}
                      </span>
                    )}
                    okText={t('redemptions.btn_revoke')}
                    cancelText={t('common.cancel')}
                    okButtonProps={{ danger: true }}
                    onConfirm={() => revokeSpace(row)}
                  >
                    <Tooltip title={t('redemptions.ucp_tooltip_revoke_space')}>
                      <Button htmlType="button" type="text" danger size="small" icon={<RollbackOutlined />} />
                    </Tooltip>
                  </Popconfirm>
                ) : null}
                {!readOnly && row.source === 'balance' && row.status !== 'returned' && row.redemption_id ? (
                  <Popconfirm
                    placement="topRight"
                    title={t('redemptions.ucp_pop_refund_balance_title')}
                    description={(
                      <span style={{ display: 'block', width: 220, whiteSpace: 'normal' }}>
                        {row.log_id
                          ? t('redemptions.ucp_pop_refund_balance_log_desc')
                          : t('redemptions.ucp_pop_refund_balance_all_desc')}
                      </span>
                    )}
                    okText={t('redemptions.btn_return')}
                    cancelText={t('common.cancel')}
                    okButtonProps={{ danger: true }}
                    onConfirm={() => refundBalance(row)}
                  >
                    <Tooltip title={t('redemptions.ucp_tooltip_refund_balance')}>
                      <Button htmlType="button" type="text" danger size="small" icon={<RollbackOutlined />} />
                    </Tooltip>
                  </Popconfirm>
                ) : null}
                {!readOnly && row.voidable ? (
                  <>
                    <Popconfirm title={t('redemptions.ucp_pop_void_card_title')} onConfirm={() => voidRow(row)}>
                      <Tooltip title={t('redemptions.btn_void')}>
                        <Button htmlType="button" type="text" danger size="small" icon={<StopOutlined />} />
                      </Tooltip>
                    </Popconfirm>
                    {(row.source === 'purchase' || row.voucher_type !== 'count') && (
                      <Tooltip title={t('redemptions.ucp_tooltip_refund_void')}>
                        <Button
                          htmlType="button"
                          type="text"
                          danger
                          size="small"
                          icon={<PayCircleOutlined />}
                          onClick={() => openRefundModal(row)}
                        />
                      </Tooltip>
                    )}
                  </>
                ) : null}
              </Space>
            ),
          },
        ]}
      />
      <Modal
        title={detail?.name || t('redemptions.ucp_tab_title')}
        open={!!detail}
        onCancel={() => setDetail(null)}
        footer={null}
        width={440}
        destroyOnHidden
      >
        {detail ? (
          <Descriptions size="small" column={1} bordered>
            <Descriptions.Item label={t('redemptions.ucp_col_name')}>{detail.name || '—'}</Descriptions.Item>
            <Descriptions.Item label={t('redemptions.ucp_col_type')}>
              {detail.source === 'balance'
                ? t('redemptions.ucp_type_balance')
                : detail.source === 'playground_space'
                  ? t('redemptions.ucp_type_space')
                  : detail.source === 'redeem'
                    ? (detail.voucher_type === 'count' ? t('redemptions.ucp_type_model_voucher_count') : t('redemptions.ucp_type_model_voucher'))
                    : detail.offer_kind === 'subscription'
                      ? t('redemptions.ucp_type_subscription')
                      : t('redemptions.ucp_type_pack')}
            </Descriptions.Item>
            <Descriptions.Item label={t('redemptions.ucp_col_source')}>
              {detail.source === 'balance'
                ? t('redemptions.ucp_source_balance')
                : detail.source === 'playground_space'
                  ? t('redemptions.ucp_source_space_redeem')
                  : detail.source === 'redeem'
                    ? t('redemptions.ucp_source_redeem')
                    : detail.pay_method === 'admin'
                      ? t('redemptions.ucp_source_admin')
                      : t('redemptions.ucp_source_purchase')}
            </Descriptions.Item>
            <Descriptions.Item label={t('redemptions.status')}>{STATUS_KEY[detail.status] ? t(STATUS_KEY[detail.status]) : detail.status}</Descriptions.Item>
            <Descriptions.Item label={detail.source === 'playground_space' ? t('redemptions.ucp_detail_storage_label') : detail.source === 'balance' ? t('redemptions.ucp_detail_face_value_label') : detail.voucher_type === 'count' ? t('redemptions.ucp_detail_remaining_count_label') : t('redemptions.ucp_detail_remaining_face_label')}>
              {detail.source === 'playground_space'
                ? `${detail.space_mb || 0} MB`
                : detail.source === 'balance'
                  ? (() => {
                    const sys = Number(detail.system_amount || 0);
                    const gift = Number(detail.gift_amount || 0);
                    if (gift > 0) {
                      return sys > 0
                        ? t('redemptions.ucp_detail_sys_gift_full', { total: detail.face_value, sys, gift })
                        : t('redemptions.ucp_detail_gift_only_full', { total: detail.face_value });
                    }
                    return String(detail.face_value);
                  })()
                  : detail.voucher_type === 'count'
                    ? `${Math.round(Number(detail.remaining || 0))} / ${Math.round(Number(detail.face_value || 0))} ${t('redemptions.times_unit')}`
                    : detail.face_value > 0
                      ? `${detail.remaining} / ${detail.face_value}${Number(detail.worth_value || 0) > detail.face_value ? t('redemptions.ucp_detail_worth_suffix', { worth: detail.worth_value }) : ''}`
                      : '—'}
            </Descriptions.Item>
            {detail.source === 'purchase' && (
              <>
                <Descriptions.Item label={t('redemptions.ucp_col_price_paid')}>
                  {currencySymbol}{fmtNum(Number(detail.price_paid || 0))}
                </Descriptions.Item>
                <Descriptions.Item label={t('redemptions.ucp_col_order_no')}>
                  {detail.order_no ? (
                    <Typography.Text copyable={{ text: detail.order_no }} className="font-mono text-xs">
                      {detail.order_no}
                    </Typography.Text>
                  ) : (
                    '—'
                  )}
                </Descriptions.Item>
                {detail.voucher_type !== 'count' && (
                  <Descriptions.Item label={t('redemptions.ucp_detail_discount_label')}>
                    {detail.credit_discount != null && detail.credit_discount > 0 && detail.credit_discount < 1
                      ? `${t('redemptions.zhe_unit', { val: Number((detail.credit_discount * 10).toFixed(2)), pct: Number((detail.credit_discount * 100).toFixed(1)) })} (${detail.credit_discount})`
                      : detail.credit_discount != null && Math.abs(detail.credit_discount - 1) < 1e-6
                        ? t('redemptions.ucp_detail_original_price')
                        : Object.keys(detail.model_discounts || {}).length > 0
                          ? Object.entries(detail.model_discounts || {})
                            .map(([k, v]) => `${k}: ${t('redemptions.zhe_unit', { val: Number((Number(v) * 10).toFixed(2)), pct: Number((Number(v) * 100).toFixed(1)) })}`)
                            .join('、')
                          : t('redemptions.ucp_detail_follow_site_discount', '跟随站点模型折扣')}
                  </Descriptions.Item>
                )}
              </>
            )}
            <Descriptions.Item label={t('redemptions.ucp_detail_allowed_models')}>
              {detail.source === 'balance'
                ? (Number(detail.system_amount || 0) > 0 && Number(detail.gift_amount || 0) > 0
                  ? t('redemptions.ucp_detail_credited_both')
                  : Number(detail.gift_amount || 0) > 0
                    ? t('redemptions.ucp_detail_credited_gift')
                    : t('redemptions.ucp_detail_credited_sys'))
                : detail.source === 'playground_space'
                  ? t('redemptions.ucp_detail_space_desc')
                  : (detail.models || []).length > 0
                    ? detail.models
                        .map((m) => {
                          const cap = detail.model_counts?.[m];
                          if (detail.voucher_type === 'count' && cap != null && cap > 0) {
                            const rem = detail.model_remaining?.[m] ?? cap;
                            return `${m} (${Math.round(rem)}/${Math.round(cap)}${t('redemptions.times_unit')})`;
                          }
                          return m;
                        })
                        .join('、')
                    : detail.face_value > 0
                      ? t('redemptions.ucp_detail_all_models')
                      : '—'}
            </Descriptions.Item>
            {detail.code ? (
              <Descriptions.Item label={t('redemptions.code')}>
                <Typography.Text copyable={{ text: detail.code }} className="font-mono text-xs">{detail.code}</Typography.Text>
              </Descriptions.Item>
            ) : null}
            <Descriptions.Item label={t('redemptions.ucp_col_expires')}>
              <Space size={6} wrap>
                <span>
                  {detail.source === 'balance' ? '—' : detail.expires_at ? formatApiDateTime(detail.expires_at) : t('redemptions.ucp_long_term')}
                </span>
                {!readOnly && detail.source !== 'balance' && detail.status !== 'voided' && detail.status !== 'returned' ? (
                  <Button
                    htmlType="button"
                    type="link"
                    size="small"
                    icon={<EditOutlined />}
                    style={{ padding: 0, height: 'auto', fontSize: 12 }}
                    onClick={() => openEditExpiryModal(detail)}
                  >
                    {t('common.edit', { defaultValue: '编辑' })}
                  </Button>
                ) : null}
              </Space>
            </Descriptions.Item>
            <Descriptions.Item label={t('redemptions.ucp_col_time')}>
              {detail.created_at ? formatApiDateTime(detail.created_at) : '—'}
            </Descriptions.Item>
          </Descriptions>
        ) : null}
      </Modal>
      <Modal
        title={t('redemptions.ucp_refund_void_modal_title')}
        open={!!refundTarget}
        onCancel={() => setRefundTarget(null)}
        onOk={submitRefundVoid}
        confirmLoading={refundSubmitting}
        okText={t('redemptions.ucp_refund_void_ok')}
        cancelText={t('common.cancel')}
        okButtonProps={{ danger: true, disabled: !refundCalc || refundCalc.previewAmount <= 0 }}
        width={540}
        destroyOnHidden
      >
        {refundTarget && refundCalc ? (
          <Space vertical size="middle" style={{ width: '100%' }}>
            <Descriptions size="small" column={2} bordered>
              <Descriptions.Item label={t('redemptions.ucp_col_name')} span={2}>
                {refundTarget.name || '—'}
              </Descriptions.Item>
              {refundCalc.isPurchase && (
                <>
                  <Descriptions.Item label={t('redemptions.ucp_col_price_paid')}>
                    <Typography.Text strong>
                      {currencySymbol}{refundCalc.pricePaid}
                    </Typography.Text>
                  </Descriptions.Item>
                  <Descriptions.Item label={t('redemptions.ucp_col_order_no')}>
                    {refundTarget.order_no ? (
                      <Typography.Text copyable={{ text: refundTarget.order_no }} className="font-mono text-xs">
                        {refundTarget.order_no}
                      </Typography.Text>
                    ) : (
                      '—'
                    )}
                  </Descriptions.Item>
                </>
              )}
              {refundCalc.faceValue > 0 && (
                <>
                  <Descriptions.Item label={refundTarget.voucher_type === 'count' ? t('redemptions.ucp_detail_remaining_count_label') : t('redemptions.ucp_detail_remaining_face_label')}>
                    <Typography.Text strong>
                      {refundTarget.voucher_type === 'count'
                        ? `${Math.round(refundCalc.remaining)} / ${Math.round(refundCalc.faceValue)} ${t('redemptions.times_unit')}`
                        : `${refundCalc.remaining} / ${refundCalc.faceValue}`}
                    </Typography.Text>
                  </Descriptions.Item>
                  <Descriptions.Item label={t('redemptions.ucp_refund_used_label')}>
                    {refundTarget.voucher_type === 'count'
                      ? `${Math.round(refundCalc.usedFace)} ${t('redemptions.times_unit')}`
                      : refundCalc.usedFace}
                  </Descriptions.Item>
                </>
              )}
            </Descriptions>

            <div>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                {t('redemptions.ucp_refund_mode_label')}
              </Typography.Text>
              <Radio.Group
                value={refundMode}
                onChange={(e) => setRefundMode(e.target.value)}
                style={{ width: '100%' }}
              >
                <Space vertical size={8} style={{ width: '100%' }}>
                  {refundCalc.isPurchase && refundCalc.pricePaid > 0 && refundCalc.faceValue > 0 && refundCalc.remaining > 0 && (
                    <Radio value="pro_rata_price">
                      <span>
                        <Typography.Text strong>
                          {t('redemptions.ucp_refund_mode_pro_rata_price')}：{currencySymbol}{refundCalc.proRataPrice}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {t('redemptions.ucp_refund_mode_pro_rata_price_desc', { pct: refundCalc.facePct })}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  {refundCalc.isPurchase && refundCalc.pricePaid > 0 && (
                    <Radio value="full_price">
                      <span>
                        <Typography.Text strong>
                          {t('redemptions.ucp_refund_mode_full_price')}：{currencySymbol}{refundCalc.pricePaid}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {t('redemptions.ucp_refund_mode_full_price_desc')}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  {refundCalc.isPurchase && refundTarget.voucher_type !== 'count' && refundCalc.pricePaid > 0 && refundCalc.faceValue > 0 && refundCalc.usedFace > 0 && (
                    <Radio value="deduct_used_price" disabled={refundCalc.deductUsedPrice <= 0}>
                      <span>
                        <Typography.Text strong={refundCalc.deductUsedPrice > 0} type={refundCalc.deductUsedPrice <= 0 ? 'secondary' : undefined}>
                          {t('redemptions.ucp_refund_mode_deduct_used_price')}：{currencySymbol}{refundCalc.deductUsedPrice}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {refundCalc.deductUsedPrice > 0
                            ? t('redemptions.ucp_refund_mode_deduct_used_price_desc', {
                                paid: `${currencySymbol}${refundCalc.pricePaid}`,
                                used: refundCalc.usedFace,
                              })
                            : t('redemptions.ucp_refund_mode_deduct_used_exceeded', {
                                paid: `${currencySymbol}${refundCalc.pricePaid}`,
                                used: refundCalc.usedFace,
                              })}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  {refundCalc.isPurchase && refundCalc.pricePaid > 0 && (refundCalc.faceValue <= 0 || refundTarget.voucher_type === 'count') && refundCalc.hasProRataTime && (
                    <Radio value="pro_rata_time">
                      <span>
                        <Typography.Text strong>
                          {t('redemptions.ucp_refund_mode_pro_rata_time')}：{currencySymbol}{refundCalc.proRataTimePrice}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {t('redemptions.ucp_refund_mode_pro_rata_time_desc', { pct: refundCalc.timePct })}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  {refundTarget.voucher_type !== 'count' && refundCalc.faceValue > 0 && refundCalc.remaining > 0 && (
                    <Radio value="remaining_face">
                      <span>
                        <Typography.Text strong>
                          {t('redemptions.ucp_refund_mode_remaining_face')}：{currencySymbol}{refundCalc.remaining}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {t('redemptions.ucp_refund_mode_remaining_face_desc')}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  {refundTarget.voucher_type !== 'count' && refundCalc.faceValue > 0 && (refundCalc.pricePaid <= 0 || refundCalc.remaining < refundCalc.faceValue) && (
                    <Radio value="full_face">
                      <span>
                        <Typography.Text strong>
                          {t('redemptions.ucp_refund_mode_full_face')}：{currencySymbol}{refundCalc.faceValue}
                        </Typography.Text>
                        <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
                          {t('redemptions.ucp_refund_mode_full_face_desc')}
                        </Typography.Text>
                      </span>
                    </Radio>
                  )}

                  <Radio value="custom">
                    <Space align="center" wrap>
                      <Typography.Text strong>{t('redemptions.ucp_refund_mode_custom')}：</Typography.Text>
                      <InputNumber
                        size="small"
                        min={0.000001}
                        max={1000000}
                        precision={6}
                        style={{ width: 180 }}
                        placeholder={t('redemptions.ucp_refund_mode_custom_placeholder')}
                        value={refundCustomAmount}
                        onClick={(e) => e.stopPropagation()}
                        onChange={(val) => {
                          setRefundMode('custom');
                          setRefundCustomAmount(typeof val === 'number' ? val : null);
                        }}
                      />
                    </Space>
                  </Radio>
                </Space>
              </Radio.Group>
            </div>

            <div>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                {t('redemptions.ucp_refund_wallet_label')}
              </Typography.Text>
              <Radio.Group
                value={refundWallet}
                onChange={(e) => setRefundWallet(e.target.value)}
                options={[
                  { value: 'system', label: t('redemptions.ucp_refund_wallet_system') },
                  { value: 'gift', label: t('redemptions.ucp_refund_wallet_gift') },
                ]}
              />
            </div>

            {refundCalc.isPurchase && refundCalc.pricePaid > 0 && refundCalc.previewAmount > refundCalc.pricePaid && (
              <Alert
                type="warning"
                showIcon
                title={t('redemptions.ucp_refund_over_paid_warn', {
                  refund: `${currencySymbol}${refundCalc.previewAmount}`,
                  paid: `${currencySymbol}${refundCalc.pricePaid}`,
                })}
              />
            )}

            <Alert
              type="info"
              showIcon
              title={t('redemptions.ucp_refund_summary_tip', {
                wallet:
                  refundWallet === 'gift'
                    ? t('redemptions.ucp_refund_wallet_gift')
                    : t('redemptions.ucp_refund_wallet_system'),
                amount: `${currencySymbol}${refundCalc.previewAmount}`,
              })}
            />
          </Space>
        ) : null}
      </Modal>
      <Modal
        title={t('redemptions.ucp_edit_expiry_modal_title', { defaultValue: '修改卡券到期有效期' })}
        open={!!expiryTarget}
        onCancel={() => setExpiryTarget(null)}
        onOk={submitEditExpiry}
        confirmLoading={expirySubmitting}
        okText={t('common.confirm', { defaultValue: '确定' })}
        cancelText={t('common.cancel')}
        width={440}
        destroyOnHidden
      >
        {expiryTarget ? (
          <Space vertical size="middle" style={{ width: '100%' }}>
            <Descriptions size="small" column={1} bordered>
              <Descriptions.Item label={t('redemptions.ucp_col_name')}>
                {expiryTarget.name || '—'}
              </Descriptions.Item>
              <Descriptions.Item label={t('redemptions.ucp_col_expires')}>
                {expiryTarget.expires_at ? formatApiDateTime(expiryTarget.expires_at) : t('redemptions.ucp_long_term')}
              </Descriptions.Item>
            </Descriptions>

            <div>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                {t('redemptions.ucp_expiry_mode_label', { defaultValue: '新有效期设置' })}
              </Typography.Text>
              <Radio.Group
                value={expiryMode}
                onChange={(e) => {
                  const val = e.target.value as 'permanent' | 'custom';
                  setExpiryMode(val);
                  if (val === 'custom' && (!expiryDate || !expiryDate.isValid())) {
                    const base = parseApiTimeAsUtc(expiryTarget.expires_at);
                    setExpiryDate(base ? dayjs(base) : dayjs().add(30, 'day'));
                  }
                }}
              >
                <Radio value="custom">{t('redemptions.ucp_expiry_mode_custom', { defaultValue: '指定到期时间' })}</Radio>
                <Radio value="permanent">{t('redemptions.ucp_long_term')}</Radio>
              </Radio.Group>
            </div>

            {expiryMode === 'custom' && (
              <Space vertical size={8} style={{ width: '100%' }}>
                <DatePicker
                  showTime={{ format: 'HH:mm:ss' }}
                  format="YYYY-MM-DD HH:mm:ss"
                  style={{ width: '100%' }}
                  value={expiryDate}
                  onChange={(val) => setExpiryDate(val)}
                  placeholder={t('redemptions.ucp_expiry_select_warning', { defaultValue: '请选择到期时间' })}
                />
                <Space size={4} wrap>
                  {[1, 7, 30, 90, 365].map((days) => (
                    <Button
                      key={days}
                      htmlType="button"
                      size="small"
                      onClick={() => {
                        const base = expiryDate && expiryDate.isValid() && expiryDate.isAfter(dayjs())
                          ? expiryDate
                          : dayjs();
                        setExpiryDate(base.add(days, 'day'));
                      }}
                    >
                      {t('redemptions.ucp_plus_days', '+{{days}}天', { days })}
                    </Button>
                  ))}
                </Space>
              </Space>
            )}
          </Space>
        ) : null}
      </Modal>
      <Modal
        title={t('redemptions.ucp_btn_grant')}
        open={grantOpen}
        onCancel={() => setGrantOpen(false)}
        onOk={grant}
        confirmLoading={granting}
        okText={t('redemptions.ucp_grant_ok')}
        cancelText={t('common.cancel')}
        destroyOnHidden
      >
        <Select
          style={{ width: '100%' }}
          placeholder={t('redemptions.ucp_select_plan_placeholder')}
          value={planId ?? undefined}
          onChange={(value) => {
            setPlanId(value);
            const next = grantCycles(t, plans.find((plan) => plan.id === value));
            setGrantCycle(next[0]?.value || '');
          }}
          options={plans.map((plan) => ({ value: plan.id, label: plan.name }))}
        />
        {cycles.length > 0 && (
          <Select
            style={{ width: '100%', marginTop: 8 }}
            value={grantCycle || cycles[0].value}
            onChange={setGrantCycle}
            options={cycles}
          />
        )}
      </Modal>
      <Modal
        title={t('redemptions.ucp_btn_redeem_for_user')}
        open={redeemOpen}
        onCancel={() => setRedeemOpen(false)}
        onOk={redeem}
        confirmLoading={redeeming}
        okText={t('redemptions.ucp_redeem_ok')}
        cancelText={t('common.cancel')}
        destroyOnHidden
      >
        <Input
          value={code}
          placeholder={t('redemptions.code')}
          onChange={(event) => setCode(event.target.value)}
          onPressEnter={redeem}
        />
      </Modal>
    </div>
  );
}
