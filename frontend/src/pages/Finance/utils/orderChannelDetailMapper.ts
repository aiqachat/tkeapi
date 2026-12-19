/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from '../../../i18n';

interface ChannelDetailItem {
  label: string;
  value: string;
  copyable?: boolean;
  tagColor?: string;
  highlight?: boolean;
}

interface ChannelDetailGroup {
  title: string;
  items: ChannelDetailItem[];
}

interface ParsedChannelDetail {
  supported: boolean;
  isEmptyRecord: boolean;
  emptyMessage?: string;
  groups: ChannelDetailGroup[];
}

const BANK_TYPE_MAP: Record<string, [string, string]> = {
  OTHERS: ['finance.cd_bank_others', '微信零钱 / 其他'],
  CFT: ['finance.cd_bank_cft', '微信零钱'],
  LQT: ['finance.cd_bank_lqt', '零钱通'],
  ALIPAYACCOUNT: ['finance.cd_bank_alipay', '支付宝余额'],
  PCREDIT: ['finance.cd_bank_pcredit', '蚂蚁花呗'],
  FINANCEACCOUNT: ['finance.cd_bank_yuebao', '余额宝'],
  BANKCARD: ['finance.cd_bank_card', '银行卡'],
  COUPON: ['finance.cd_bank_coupon', '红包 / 代金券'],
  POINT: ['finance.cd_bank_point', '集分宝'],
  ICBC_DEBIT: ['finance.cd_bank_icbc_debit', '工商银行（储蓄卡）'],
  ICBC_CREDIT: ['finance.cd_bank_icbc_credit', '工商银行（信用卡）'],
  ABC_DEBIT: ['finance.cd_bank_abc_debit', '农业银行（储蓄卡）'],
  ABC_CREDIT: ['finance.cd_bank_abc_credit', '农业银行（信用卡）'],
  CCB_DEBIT: ['finance.cd_bank_ccb_debit', '建设银行（储蓄卡）'],
  CCB_CREDIT: ['finance.cd_bank_ccb_credit', '建设银行（信用卡）'],
  BOC_DEBIT: ['finance.cd_bank_boc_debit', '中国银行（储蓄卡）'],
  BOC_CREDIT: ['finance.cd_bank_boc_credit', '中国银行（信用卡）'],
  CMB_DEBIT: ['finance.cd_bank_cmb_debit', '招商银行（储蓄卡）'],
  CMB_CREDIT: ['finance.cd_bank_cmb_credit', '招商银行（信用卡）'],
  COMM_DEBIT: ['finance.cd_bank_comm_debit', '交通银行（储蓄卡）'],
  COMM_CREDIT: ['finance.cd_bank_comm_credit', '交通银行（信用卡）'],
  PSBC_DEBIT: ['finance.cd_bank_psbc_debit', '邮储银行（储蓄卡）'],
  PSBC_CREDIT: ['finance.cd_bank_psbc_credit', '邮储银行（信用卡）'],
  SPDB_DEBIT: ['finance.cd_bank_spdb_debit', '浦发银行（储蓄卡）'],
  SPDB_CREDIT: ['finance.cd_bank_spdb_credit', '浦发银行（信用卡）'],
  CIB_DEBIT: ['finance.cd_bank_cib_debit', '兴业银行（储蓄卡）'],
  CIB_CREDIT: ['finance.cd_bank_cib_credit', '兴业银行（信用卡）'],
  CMBC_DEBIT: ['finance.cd_bank_cmbc_debit', '民生银行（储蓄卡）'],
  CMBC_CREDIT: ['finance.cd_bank_cmbc_credit', '民生银行（信用卡）'],
  CITIC_DEBIT: ['finance.cd_bank_citic_debit', '中信银行（储蓄卡）'],
  CITIC_CREDIT: ['finance.cd_bank_citic_credit', '中信银行（信用卡）'],
  PAB_DEBIT: ['finance.cd_bank_pab_debit', '平安银行（储蓄卡）'],
  PAB_CREDIT: ['finance.cd_bank_pab_credit', '平安银行（信用卡）'],
  GDB_DEBIT: ['finance.cd_bank_gdb_debit', '广发银行（储蓄卡）'],
  GDB_CREDIT: ['finance.cd_bank_gdb_credit', '广发银行（信用卡）'],
  CEB_DEBIT: ['finance.cd_bank_ceb_debit', '光大银行（储蓄卡）'],
  CEB_CREDIT: ['finance.cd_bank_ceb_credit', '光大银行（信用卡）'],
};

const EXTRA_KEY_LABEL_MAP: Record<string, [string, string]> = {
  channel_id: ['finance.cd_extra_channel_id', '渠道号'],
  trans_card_type: ['finance.cd_extra_card_type', '卡类型'],
  card_no: ['finance.cd_extra_card_no', '脱敏卡号'],
  out_org_code: ['finance.cd_extra_out_org_code', '机构编码'],
  settle_merchant_no: ['finance.cd_extra_settle_merchant_no', '结算商户号'],
  settle_term_no: ['finance.cd_extra_settle_term_no', '结算终端号'],
  split_mark: ['finance.cd_extra_split_mark', '分账标识'],
  busi_type: ['finance.cd_extra_busi_type', '业务类型'],
  pay_mode: ['finance.cd_extra_pay_mode', '支付方式'],
  acc_type: ['finance.cd_extra_acc_type', '账户类型'],
  remark: ['finance.cd_extra_remark', '渠道备注'],
  attach: ['finance.cd_extra_attach', '附加数据'],
  subject: ['finance.cd_extra_subject', '订单标题'],
  body: ['finance.cd_extra_body', '商品描述'],
  seller_id: ['finance.cd_extra_seller_id', '卖家支付宝 UID'],
  seller_email: ['finance.cd_extra_seller_email', '卖家支付宝账号'],
  store_id: ['finance.cd_extra_store_id', '商户门店编号'],
  Store_name: ['finance.cd_extra_store_name', '商户门店名称'],
  terminal_id: ['finance.cd_extra_terminal_id', '商户机具终端编号'],
};

function formatFenToYuan(val: unknown, currencySymbol = '¥'): string | null {
  if (val === null || val === undefined || val === '') return null;
  const n = typeof val === 'number' ? val : Number(String(val).trim());
  if (!Number.isFinite(n)) return null;
  return `${currencySymbol}${(n / 100).toFixed(2)}`;
}

function formatYuanStr(val: unknown, currencySymbol = '¥'): string | null {
  if (val === null || val === undefined || val === '') return null;
  const n = typeof val === 'number' ? val : Number(String(val).trim());
  if (!Number.isFinite(n)) return String(val);
  return `${currencySymbol}${n.toFixed(2)}`;
}

function formatCompactTime(val: unknown): string | null {
  if (val === null || val === undefined || val === '') return null;
  const s = String(val).trim();
  if (/^\d{14}$/.test(s)) {
    return `${s.slice(0, 4)}-${s.slice(4, 6)}-${s.slice(6, 8)} ${s.slice(8, 10)}:${s.slice(10, 12)}:${s.slice(12, 14)}`;
  }
  if (/^\d{4}-\d{2}-\d{2}T/.test(s)) {
    const d = new Date(s);
    if (!Number.isNaN(d.getTime())) {
      const pad = (n: number) => String(n).padStart(2, '0');
      return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
    }
  }
  return s;
}

function formatBankType(val: unknown): string | null {
  if (val === null || val === undefined || val === '') return null;
  const s = String(val).trim();
  if (!s) return null;
  const entry = BANK_TYPE_MAP[s];
  return entry ? i18n.t(entry[0], entry[1]) : s;
}

function formatLakalaOrderStatus(status: unknown): { text: string; color: string } | null {
  if (status === null || status === undefined || status === '') return null;
  const s = String(status).trim().toUpperCase();
  const map: Record<string, { text: string; color: string }> = {
    '0': { text: i18n.t('orders.status_unpaid', '待支付'), color: 'processing' },
    '1': { text: i18n.t('finance.cd_status_paying', '支付中'), color: 'processing' },
    '2': { text: i18n.t('finance.cd_status_paid', '支付成功'), color: 'success' },
    SUCCESS: { text: i18n.t('finance.cd_status_paid', '支付成功'), color: 'success' },
    '3': { text: i18n.t('finance.cd_status_fail', '支付失败'), color: 'error' },
    FAIL: { text: i18n.t('finance.cd_status_fail', '支付失败'), color: 'error' },
    '4': { text: i18n.t('common.expired', '已过期'), color: 'default' },
    '5': { text: i18n.t('invoices_page.status_cancelled', '已取消'), color: 'default' },
    '6': { text: i18n.t('finance.cd_status_refunded', '部分或全额退款'), color: 'warning' },
    '7': { text: i18n.t('finance.cd_status_closed_order', '已关单'), color: 'default' },
    CLOSED: { text: i18n.t('finance.cd_status_closed_order', '已关单'), color: 'default' },
  };
  return map[s] || { text: s, color: 'default' };
}

function formatLakalaPayMode(val: unknown): string | null {
  if (val === null || val === undefined || val === '') return null;
  const s = String(val).trim().toUpperCase();
  const map: Record<string, string> = {
    WECHAT: i18n.t('recharge.wechat_pay', '微信支付'),
    WX: i18n.t('recharge.wechat_pay', '微信支付'),
    '41': i18n.t('recharge.wechat_pay', '微信支付'),
    ALIPAY: i18n.t('recharge.alipay', '支付宝'),
    ALI: i18n.t('recharge.alipay', '支付宝'),
    '42': i18n.t('recharge.alipay', '支付宝'),
    UQRCODEPAY: i18n.t('finance.cd_mode_unionpay', '银联云闪付'),
    UNION: i18n.t('finance.cd_mode_unionpay', '银联云闪付'),
    CARD: i18n.t('finance.cd_mode_card', '银行卡刷卡'),
    '00': i18n.t('finance.cd_mode_debit', '借记卡'),
    '01': i18n.t('finance.cd_mode_credit', '贷记卡（信用卡）'),
  };
  return map[s] || String(val);
}

function parseLakalaDetail(raw: Record<string, any>, currencySymbol: string): ChannelDetailGroup[] {
  const groups: ChannelDetailGroup[] = [];
  const usedKeys = new Set<string>([
    '_synced',
    '_empty',
    'code',
    'msg',
    'resp_data',
    'trade_state',
    'out_trade_no',
    'trade_no',
  ]);

  const orderItems: ChannelDetailItem[] = [];
  const pushItem = (
    target: ChannelDetailItem[],
    key: string,
    label: string,
    value: string | null | undefined,
    opts?: { copyable?: boolean; tagColor?: string; highlight?: boolean }
  ) => {
    usedKeys.add(key);
    if (value !== null && value !== undefined && String(value).trim() !== '') {
      target.push({ label, value: String(value).trim(), ...opts });
    }
  };

  const statusInfo = formatLakalaOrderStatus(raw.order_status ?? raw.trade_state);
  if (statusInfo) {
    usedKeys.add('order_status');
    orderItems.push({
      label: i18n.t('finance.cd_lakala_order_status', '渠道订单状态'),
      value: statusInfo.text,
      tagColor: statusInfo.color,
    });
  }

  pushItem(orderItems, 'pay_order_no', i18n.t('finance.cd_lakala_pay_order_no', '拉卡拉支付订单号'), raw.pay_order_no, { copyable: true });
  pushItem(orderItems, 'out_order_no', i18n.t('finance.cd_merchant_order_no', '商户订单号'), raw.out_order_no || raw.out_trade_no, {
    copyable: true,
  });
  pushItem(orderItems, 'order_info', i18n.t('finance.cd_order_info', '订单商品标题'), raw.order_info);
  pushItem(
    orderItems,
    'total_amount',
    i18n.t('finance.cd_channel_total_amount', '渠道订单总金额'),
    formatFenToYuan(raw.total_amount, currencySymbol),
    { highlight: true }
  );
  pushItem(
    orderItems,
    'payer_amount',
    i18n.t('finance.cd_buyer_paid_amount', '买家实付金额'),
    formatFenToYuan(raw.payer_amount, currencySymbol),
    { highlight: true }
  );
  pushItem(
    orderItems,
    'discount_amount',
    i18n.t('finance.cd_channel_discount_amount', '渠道营销优惠金额'),
    formatFenToYuan(raw.discount_amount, currencySymbol)
  );
  pushItem(
    orderItems,
    'settle_amount',
    i18n.t('finance.cd_channel_settle_amount', '渠道结算金额'),
    formatFenToYuan(raw.settle_amount, currencySymbol)
  );
  pushItem(
    orderItems,
    'fee_amount',
    i18n.t('finance.cd_channel_fee_amount', '渠道返回手续费'),
    formatFenToYuan(raw.fee_amount ?? raw.fee_amt, currencySymbol)
  );
  usedKeys.add('fee_amt');
  pushItem(orderItems, 'pay_mode', i18n.t('finance.cd_actual_pay_mode', '实际支付方式'), formatLakalaPayMode(raw.pay_mode || raw.acc_type));
  usedKeys.add('acc_type');
  pushItem(orderItems, 'bank_type', i18n.t('finance.cd_pay_bank_channel', '付款银行 / 渠道'), formatBankType(raw.bank_type));
  pushItem(orderItems, 'acc_trade_no', i18n.t('finance.cd_official_trade_no', '微信/支付宝官方单号'), raw.acc_trade_no || raw.channel_trx_no, {
    copyable: true,
  });
  usedKeys.add('channel_trx_no');
  pushItem(orderItems, 'log_no', i18n.t('finance.cd_lakala_log_no', '拉卡拉清分流水号'), raw.log_no, { copyable: true });
  pushItem(orderItems, 'user_id1', i18n.t('finance.cd_payer_id', '付款人标识 (OpenID/UID)'), raw.user_id1 || raw.user_id2, {
    copyable: true,
  });
  usedKeys.add('user_id2');
  pushItem(orderItems, 'merchant_no', i18n.t('finance.cd_lakala_merchant_no', '拉卡拉商户号'), raw.merchant_no, { copyable: true });
  pushItem(orderItems, 'term_no', i18n.t('finance.cd_lakala_term_no', '拉卡拉终端号'), raw.term_no, { copyable: true });
  pushItem(
    orderItems,
    'order_create_time',
    i18n.t('finance.cd_cashier_create_time', '收银台创建时间'),
    formatCompactTime(raw.order_create_time)
  );
  pushItem(
    orderItems,
    'order_efficient_time',
    i18n.t('finance.cd_cashier_expire_time', '收银台过期时间'),
    formatCompactTime(raw.order_efficient_time)
  );
  pushItem(
    orderItems,
    'order_finish_time',
    i18n.t('finance.cd_trade_finish_time', '交易完成时间'),
    formatCompactTime(raw.order_finish_time || raw.pay_time || raw.trade_time)
  );
  usedKeys.add('pay_time');
  usedKeys.add('trade_time');

  if (orderItems.length > 0) {
    groups.push({ title: i18n.t('finance.cd_group_lakala_order', '拉卡拉收银台订单信息'), items: orderItems });
  }

  // 解析拉卡拉交易流水列表 order_trn_list
  usedKeys.add('order_trn_list');
  if (Array.isArray(raw.order_trn_list) && raw.order_trn_list.length > 0) {
    raw.order_trn_list.forEach((trn: Record<string, any>, idx: number) => {
      if (!trn || typeof trn !== 'object') return;
      const trnItems: ChannelDetailItem[] = [];
      const st = formatLakalaOrderStatus(trn.trade_state ?? trn.trade_status ?? trn.result_status);
      if (st) {
        trnItems.push({ label: i18n.t('finance.cd_trn_status', '流水交易状态'), value: st.text, tagColor: st.color });
      }
      if (trn.acc_trade_no || trn.channel_trx_no) {
        trnItems.push({
          label: i18n.t('finance.cd_official_trade_no', '微信/支付宝官方单号'),
          value: String(trn.acc_trade_no || trn.channel_trx_no),
          copyable: true,
          highlight: true,
        });
      }
      if (trn.trade_no || trn.log_no) {
        trnItems.push({
          label: i18n.t('finance.cd_lakala_trade_no', '拉卡拉交易流水号'),
          value: String(trn.trade_no || trn.log_no),
          copyable: true,
        });
      }
      const trnPayMode = formatLakalaPayMode(trn.pay_mode || trn.acc_type || trn.busi_type);
      if (trnPayMode) {
        trnItems.push({ label: i18n.t('finance.cd_pay_acc_type', '支付账户类型'), value: trnPayMode });
      }
      const trnBank = formatBankType(trn.bank_type);
      if (trnBank) {
        trnItems.push({ label: i18n.t('finance.cd_payer_fund_bank', '付款资金渠道 / 银行'), value: trnBank });
      }
      const trnTotal = formatFenToYuan(trn.total_amount ?? trn.order_amount, currencySymbol);
      if (trnTotal) {
        trnItems.push({ label: i18n.t('finance.cd_trn_amount', '流水交易金额'), value: trnTotal });
      }
      const trnPayer = formatFenToYuan(trn.payer_amount, currencySymbol);
      if (trnPayer) {
        trnItems.push({ label: i18n.t('finance.cd_payer_actual_amount', '付款人实付金额'), value: trnPayer, highlight: true });
      }
      const trnSettle = formatFenToYuan(trn.settle_amount, currencySymbol);
      if (trnSettle) {
        trnItems.push({ label: i18n.t('finance.cd_settle_clear_amount', '清算结算金额'), value: trnSettle });
      }
      const trnFee = formatFenToYuan(trn.fee_amount ?? trn.fee_amt, currencySymbol);
      if (trnFee) {
        trnItems.push({ label: i18n.t('finance.cd_lakala_channel_fee', '拉卡拉通道手续费'), value: trnFee });
      }
      const trnDiscount = formatFenToYuan(trn.discount_amount ?? trn.up_discount_amount, currencySymbol);
      if (trnDiscount) {
        trnItems.push({ label: i18n.t('finance.cd_channel_instant_discount', '渠道立减/优惠'), value: trnDiscount });
      }
      const uid = trn.user_id1 || trn.user_id2 || trn.sub_openid;
      if (uid) {
        trnItems.push({ label: i18n.t('finance.cd_payer_id', '付款人标识 (OpenID/UID)'), value: String(uid), copyable: true });
      }
      const finishTime = formatCompactTime(trn.trade_time || trn.pay_time || trn.finish_time);
      if (finishTime) {
        trnItems.push({ label: i18n.t('finance.cd_pay_finish_time', '支付完成时间'), value: finishTime });
      }
      if (trn.remark) {
        trnItems.push({ label: i18n.t('finance.cd_trn_remark', '流水备注'), value: String(trn.remark) });
      }

      if (trnItems.length > 0) {
        groups.push({
          title:
            raw.order_trn_list.length > 1
              ? i18n.t('finance.cd_group_trn_index', '交易流水明细 #{{index}}', { index: idx + 1 })
              : i18n.t('finance.cd_group_trn_single', '底层交易与付款人流水明细'),
          items: trnItems,
        });
      }
    });
  }

  // 兜底展示其余有值的非空原始字段（转换为中文说明）
  const extraItems: ChannelDetailItem[] = [];
  Object.entries(raw).forEach(([k, v]) => {
    if (usedKeys.has(k) || v === null || v === undefined || v === '' || typeof v === 'object') {
      return;
    }
    const entry = EXTRA_KEY_LABEL_MAP[k];
    const label = entry ? i18n.t(entry[0], entry[1]) : k;
    extraItems.push({ label, value: String(v) });
  });
  if (extraItems.length > 0) {
    groups.push({ title: i18n.t('finance.cd_group_extra', '其他渠道扩展信息'), items: extraItems });
  }

  return groups;
}

function parseWechatDetail(raw: Record<string, any>, currencySymbol: string): ChannelDetailGroup[] {
  const groups: ChannelDetailGroup[] = [];
  const mainItems: ChannelDetailItem[] = [];

  const stateMap: Record<string, { text: string; color: string }> = {
    SUCCESS: { text: i18n.t('finance.cd_status_paid', '支付成功'), color: 'success' },
    NOTPAY: { text: i18n.t('orders.pay_method_unpaid', '未支付'), color: 'processing' },
    USERPAYING: { text: i18n.t('finance.cd_wechat_user_paying', '用户支付中'), color: 'processing' },
    CLOSED: { text: i18n.t('orders.status_closed', '已关闭'), color: 'default' },
    REVOKED: { text: i18n.t('finance.cd_wechat_revoked', '已撤销'), color: 'default' },
    REFUND: { text: i18n.t('finance.cd_wechat_refund', '转入退款'), color: 'warning' },
    PAYERROR: { text: i18n.t('finance.cd_status_fail', '支付失败'), color: 'error' },
  };
  const tradeTypeMap: Record<string, string> = {
    NATIVE: i18n.t('finance.cd_wechat_native', '扫码支付 (Native)'),
    JSAPI: i18n.t('finance.cd_wechat_jsapi', '公众号/小程序支付 (JSAPI)'),
    MWEB: i18n.t('finance.cd_wechat_mweb', 'H5 网页支付'),
    APP: i18n.t('finance.cd_wechat_app', 'APP 支付'),
    MICROPAY: i18n.t('finance.cd_wechat_micropay', '付款码支付'),
  };

  if (raw.trade_state) {
    const st = stateMap[String(raw.trade_state).toUpperCase()] || {
      text: String(raw.trade_state),
      color: 'default',
    };
    const desc = raw.trade_state_desc ? `（${raw.trade_state_desc}）` : '';
    mainItems.push({
      label: i18n.t('finance.cd_wechat_trade_state', '微信交易状态'),
      value: `${st.text}${desc}`,
      tagColor: st.color,
    });
  }
  if (raw.transaction_id) {
    mainItems.push({
      label: i18n.t('finance.cd_wechat_transaction_id', '微信支付交易单号'),
      value: String(raw.transaction_id),
      copyable: true,
      highlight: true,
    });
  }
  if (raw.out_trade_no) {
    mainItems.push({ label: i18n.t('finance.cd_merchant_order_no', '商户订单号'), value: String(raw.out_trade_no), copyable: true });
  }
  if (raw.trade_type) {
    mainItems.push({
      label: i18n.t('finance.cd_trade_type', '交易类型'),
      value: tradeTypeMap[String(raw.trade_type).toUpperCase()] || String(raw.trade_type),
    });
  }
  if (raw.bank_type) {
    mainItems.push({
      label: i18n.t('finance.cd_pay_bank_fund', '付款银行 / 资金渠道'),
      value: formatBankType(raw.bank_type) || String(raw.bank_type),
    });
  }
  if (raw.payer?.openid) {
    mainItems.push({
      label: i18n.t('finance.cd_payer_wechat_openid', '付款人微信 OpenID'),
      value: String(raw.payer.openid),
      copyable: true,
    });
  }
  if (raw.amount && typeof raw.amount === 'object') {
    const total = formatFenToYuan(raw.amount.total, currencySymbol);
    const payerTotal = formatFenToYuan(raw.amount.payer_total, currencySymbol);
    if (total) {
      mainItems.push({ label: i18n.t('finance.cd_order_total_amount', '订单总金额'), value: total });
    }
    if (payerTotal) {
      mainItems.push({ label: i18n.t('finance.cd_user_paid_amount', '用户实付金额'), value: payerTotal, highlight: true });
    }
    if (raw.amount.payer_currency || raw.amount.currency) {
      mainItems.push({
        label: i18n.t('finance.cd_trade_currency', '交易币种'),
        value: String(raw.amount.payer_currency || raw.amount.currency),
      });
    }
  }
  if (raw.success_time) {
    mainItems.push({
      label: i18n.t('finance.cd_pay_finish_time', '支付完成时间'),
      value: formatCompactTime(raw.success_time) || String(raw.success_time),
    });
  }
  if (raw.mchid) {
    mainItems.push({ label: i18n.t('finance.cd_wechat_mchid', '微信收款商户号'), value: String(raw.mchid), copyable: true });
  }
  if (raw.appid) {
    mainItems.push({ label: i18n.t('finance.cd_wechat_appid', '微信应用 AppID'), value: String(raw.appid), copyable: true });
  }
  if (raw.attach) {
    mainItems.push({ label: i18n.t('finance.cd_attach_packet', '附加数据包'), value: String(raw.attach) });
  }

  if (mainItems.length > 0) {
    groups.push({ title: i18n.t('finance.cd_group_wechat', '微信支付官方交易详情'), items: mainItems });
  }

  if (Array.isArray(raw.promotion_detail) && raw.promotion_detail.length > 0) {
    const promoItems: ChannelDetailItem[] = [];
    raw.promotion_detail.forEach((p: Record<string, any>, idx: number) => {
      const name = p.name || p.coupon_id || i18n.t('finance.cd_promo_item', '优惠项 #{{index}}', { index: idx + 1 });
      const amt = formatFenToYuan(p.amount, currencySymbol) || '¥0.00';
      promoItems.push({ label: String(name), value: amt });
    });
    groups.push({ title: i18n.t('finance.cd_group_wechat_promo', '微信营销优惠明细'), items: promoItems });
  }

  return groups;
}

function parseAlipayDetail(raw: Record<string, any>, currencySymbol: string): ChannelDetailGroup[] {
  const groups: ChannelDetailGroup[] = [];
  const mainItems: ChannelDetailItem[] = [];

  const statusMap: Record<string, { text: string; color: string }> = {
    WAIT_BUYER_PAY: { text: i18n.t('finance.cd_alipay_wait_buyer', '交易创建，等待买家付款'), color: 'processing' },
    TRADE_SUCCESS: { text: i18n.t('finance.cd_status_paid', '支付成功'), color: 'success' },
    TRADE_FINISHED: { text: i18n.t('finance.cd_alipay_finished', '交易完结（不可退款）'), color: 'success' },
    TRADE_CLOSED: { text: i18n.t('finance.cd_alipay_closed', '交易已关闭或已全额退款'), color: 'default' },
  };
  const userTypeMap: Record<string, string> = {
    PRIVATE: i18n.t('finance.cd_alipay_private', '个人账户'),
    CORPORATE: i18n.t('finance.cd_alipay_corporate', '企业账户'),
  };

  if (raw.trade_status) {
    const st = statusMap[String(raw.trade_status).toUpperCase()] || {
      text: String(raw.trade_status),
      color: 'default',
    };
    mainItems.push({
      label: i18n.t('finance.cd_alipay_trade_status', '支付宝交易状态'),
      value: st.text,
      tagColor: st.color,
    });
  }
  if (raw.trade_no) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_trade_no', '支付宝官方交易号'),
      value: String(raw.trade_no),
      copyable: true,
      highlight: true,
    });
  }
  if (raw.out_trade_no) {
    mainItems.push({ label: i18n.t('finance.cd_merchant_order_no', '商户订单号'), value: String(raw.out_trade_no), copyable: true });
  }
  if (raw.buyer_logon_id) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_buyer_account', '买家支付宝账号'),
      value: String(raw.buyer_logon_id),
      copyable: true,
    });
  }
  if (raw.buyer_user_id || raw.buyer_open_id) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_buyer_uid', '买家支付宝 UID / OpenID'),
      value: String(raw.buyer_user_id || raw.buyer_open_id),
      copyable: true,
    });
  }
  if (raw.buyer_user_type) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_buyer_type', '买家账户类型'),
      value: userTypeMap[String(raw.buyer_user_type).toUpperCase()] || String(raw.buyer_user_type),
    });
  }
  if (raw.total_amount) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_total_amount', '交易订单总金额'),
      value: formatYuanStr(raw.total_amount, currencySymbol) || String(raw.total_amount),
    });
  }
  if (raw.buyer_pay_amount && Number(raw.buyer_pay_amount) > 0) {
    mainItems.push({
      label: i18n.t('finance.cd_buyer_paid_amount', '买家实付金额'),
      value: formatYuanStr(raw.buyer_pay_amount, currencySymbol) || String(raw.buyer_pay_amount),
      highlight: true,
    });
  }
  if (raw.receipt_amount && Number(raw.receipt_amount) > 0) {
    mainItems.push({
      label: i18n.t('finance.cd_seller_receipt_amount', '商家实收金额'),
      value: formatYuanStr(raw.receipt_amount, currencySymbol) || String(raw.receipt_amount),
    });
  }
  if (raw.invoice_amount && Number(raw.invoice_amount) > 0) {
    mainItems.push({
      label: i18n.t('finance.cd_invoiceable_amount', '可开票金额'),
      value: formatYuanStr(raw.invoice_amount, currencySymbol) || String(raw.invoice_amount),
    });
  }
  if (raw.point_amount && Number(raw.point_amount) > 0) {
    mainItems.push({
      label: i18n.t('finance.cd_alipay_point_amount', '集分宝抵扣金额'),
      value: formatYuanStr(raw.point_amount, currencySymbol) || String(raw.point_amount),
    });
  }
  if (raw.send_pay_date || raw.gmt_payment) {
    mainItems.push({
      label: i18n.t('finance.cd_buyer_pay_time', '买家打款时间'),
      value: String(raw.send_pay_date || raw.gmt_payment),
    });
  }
  if (raw.gmt_create) {
    mainItems.push({ label: i18n.t('finance.cd_trade_create_time', '交易创建时间'), value: String(raw.gmt_create) });
  }
  if (raw.subject) {
    mainItems.push({ label: i18n.t('finance.cd_extra_subject', '订单标题'), value: String(raw.subject) });
  }
  if (raw.app_id) {
    mainItems.push({ label: i18n.t('finance.cd_alipay_appid', '支付宝应用 AppID'), value: String(raw.app_id), copyable: true });
  }
  if (raw.seller_id || raw.seller_email) {
    mainItems.push({
      label: i18n.t('finance.cd_seller_id', '收款卖家标识'),
      value: String(raw.seller_email || raw.seller_id),
    });
  }

  if (mainItems.length > 0) {
    groups.push({ title: i18n.t('finance.cd_group_alipay', '支付宝官方交易详情'), items: mainItems });
  }

  let fundBills = raw.fund_bill_list;
  if (typeof fundBills === 'string') {
    try {
      fundBills = JSON.parse(fundBills);
    } catch {
      fundBills = null;
    }
  }
  if (Array.isArray(fundBills) && fundBills.length > 0) {
    const billItems: ChannelDetailItem[] = [];
    fundBills.forEach((b: Record<string, any>, idx: number) => {
      const channelName =
        formatBankType(b.fund_channel) || String(b.fund_channel || i18n.t('finance.cd_fund_channel_item', '资金渠道 #{{index}}', { index: idx + 1 }));
      const amt = formatYuanStr(b.amount, currencySymbol) || String(b.amount || '');
      billItems.push({ label: channelName, value: amt, highlight: true });
    });
    groups.push({ title: i18n.t('finance.cd_group_alipay_funds', '支付宝资金渠道构成'), items: billItems });
  }

  return groups;
}

export function isChannelDetailSupported(paymentMethod: string): boolean {
  const m = (paymentMethod || '').trim().toLowerCase();
  return m === 'alipay' || m === 'wechat' || m === 'antom' || m === 'lakala' || m.startsWith('lakala');
}

function formatAntomMinor(value: unknown, currency: unknown, currencySymbol: string): string | null {
  if (value === null || value === undefined || String(value).trim() === '') return null;
  const minor = Number(String(value).trim());
  if (!Number.isFinite(minor)) return String(value);
  const code = String(currency || '').trim().toUpperCase();
  const zero = code === 'JPY' || code === 'KRW' || code === 'VND';
  const major = zero ? minor : minor / 100;
  const amount = `${currencySymbol}${major.toFixed(zero ? 0 : 2)}`;
  return code ? `${amount} ${code}` : amount;
}

function formatAntomStatus(val: unknown): { text: string; color: string } | null {
  if (val === null || val === undefined || val === '') return null;
  const s = String(val).trim().toUpperCase();
  const map: Record<string, { text: string; color: string }> = {
    SUCCESS: { text: i18n.t('finance.cd_antom_status_success', '支付成功'), color: 'success' },
    PROCESSING: { text: i18n.t('finance.cd_antom_status_processing', '支付处理中'), color: 'processing' },
    PENDING: { text: i18n.t('finance.cd_antom_status_pending', '待支付'), color: 'warning' },
    FAIL: { text: i18n.t('finance.cd_antom_status_fail', '支付失败'), color: 'error' },
    CANCELLED: { text: i18n.t('invoices_page.status_cancelled', '已取消'), color: 'default' },
  };
  return map[s] || { text: s, color: 'default' };
}

function parseAntomDetail(raw: Record<string, any>, currencySymbol: string): ChannelDetailGroup[] {
  const items: ChannelDetailItem[] = [];
  const push = (label: string, value: string | null | undefined, opts?: { copyable?: boolean; tagColor?: string; highlight?: boolean }) => {
    if (value !== null && value !== undefined && String(value).trim() !== '') {
      items.push({ label, value: String(value).trim(), ...opts });
    }
  };
  const status = formatAntomStatus(raw.paymentStatus || raw.payment_status);
  if (status) {
    items.push({
      label: i18n.t('finance.cd_antom_payment_status', '渠道支付状态'),
      value: status.text,
      tagColor: status.color,
    });
  }
  const amount = raw.paymentAmount || raw.payment_amount || {};
  push(
    i18n.t('finance.cd_antom_payment_amount', '渠道实收金额'),
    formatAntomMinor(amount.value, amount.currency, currencySymbol),
    { highlight: true },
  );
  push(i18n.t('finance.cd_antom_payment_id', 'Antom 支付单号'), raw.paymentId || raw.payment_id, { copyable: true });
  push(i18n.t('finance.cd_merchant_order_no', '商户订单号'), raw.paymentRequestId || raw.payment_request_id, { copyable: true });
  push(i18n.t('finance.cd_antom_method', '支付方式'), raw.paymentMethodType || raw.payment_method_type);
  push(i18n.t('finance.cd_antom_create_time', '渠道创建时间'), raw.paymentCreateTime || raw.payment_create_time);
  push(i18n.t('finance.cd_antom_pay_time', '渠道支付时间'), raw.paymentTime || raw.payment_time);
  const result = raw.result || {};
  push(i18n.t('finance.cd_antom_result_code', '渠道结果码'), result.resultCode || result.result_code);
  push(i18n.t('finance.cd_antom_result_message', '渠道结果说明'), result.resultMessage || result.result_message);
  if (items.length === 0) return [];
  return [{ title: i18n.t('finance.cd_group_antom', 'Antom 官方交易详情'), items }];
}

export function parseOrderChannelDetail(
  paymentMethod: string,
  detailJson?: string | null,
  currencySymbol = '¥'
): ParsedChannelDetail {
  const m = (paymentMethod || '').trim().toLowerCase();
  if (!isChannelDetailSupported(m)) {
    return {
      supported: false,
      isEmptyRecord: true,
      emptyMessage: i18n.t('finance.cd_unsupported_channel', '当前支付渠道暂不支持扩展详情解析'),
      groups: [],
    };
  }

  if (!detailJson || !detailJson.trim()) {
    return {
      supported: true,
      isEmptyRecord: true,
      emptyMessage: i18n.t('finance.cd_empty_data', '暂无渠道详情数据'),
      groups: [],
    };
  }

  let raw: Record<string, any>;
  try {
    const parsed = JSON.parse(detailJson);
    raw = parsed?.resp_data && typeof parsed.resp_data === 'object' ? parsed.resp_data : parsed;
  } catch {
    return {
      supported: true,
      isEmptyRecord: true,
      emptyMessage: i18n.t('finance.cd_parse_error', '渠道详情数据格式无法解析'),
      groups: [],
    };
  }

  if (!raw || typeof raw !== 'object') {
    return {
      supported: true,
      isEmptyRecord: true,
      emptyMessage: i18n.t('finance.cd_empty_data', '暂无渠道详情数据'),
      groups: [],
    };
  }

  if (raw._empty) {
    return {
      supported: true,
      isEmptyRecord: true,
      emptyMessage:
        raw.sub_msg || raw.trade_state_desc || raw.msg || i18n.t('finance.cd_empty_no_trade', '用户在支付渠道侧未扫码或未产生交易记录'),
      groups: [],
    };
  }

  let groups: ChannelDetailGroup[] = [];
  if (m === 'alipay') {
    groups = parseAlipayDetail(raw, currencySymbol);
  } else if (m === 'wechat') {
    groups = parseWechatDetail(raw, currencySymbol);
  } else if (m === 'lakala' || m.startsWith('lakala')) {
    groups = parseLakalaDetail(raw, currencySymbol);
  } else if (m === 'antom') {
    groups = parseAntomDetail(raw, currencySymbol);
  }

  return {
    supported: true,
    isEmptyRecord: groups.length === 0,
    emptyMessage: groups.length === 0 ? i18n.t('finance.cd_no_extra_fields', '渠道未返回更多扩展字段') : undefined,
    groups,
  };
}
