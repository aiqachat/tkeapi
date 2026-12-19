/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import {
  App,
  Button,
  Input,
  Segmented,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  BookOutlined,
  CheckOutlined,
  CodeOutlined,
  CopyOutlined,
  InfoCircleOutlined,
  SearchOutlined,
} from '@ant-design/icons';
import { useThemeStore } from '../../../store/theme';

const { Text } = Typography;

type EndpointCategory = 'account' | 'wallet' | 'tokens' | 'logs' | 'models';

interface AdvancedApiEndpointItem {
  id: string;
  category: EndpointCategory;
  methods: ('GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE')[];
  path: string;
  title: string;
  paramsHint: string;
  description: string;
  curlBuilder: (baseUrl: string) => string;
}

const METHOD_TAG_COLORS: Record<string, string> = {
  GET: 'blue',
  POST: 'green',
  PUT: 'orange',
  PATCH: 'cyan',
  DELETE: 'red',
};

const ENDPOINT_LIST: AdvancedApiEndpointItem[] = [
  {
    id: 'get_account',
    category: 'account',
    methods: ['GET'],
    path: '/api/open/v1/account',
    title: '获取个人用户基础信息（只读）',
    paramsHint: '无参数；返回 uid、用户名、昵称、用户等级折扣、2FA 与启用状态、时区/语言与注册时间（不含钱包余额）',
    description: '只读查询当前账户权限密钥绑定的用户身份、等级折扣、偏好设置与账号安全状态。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/account" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'get_wallet',
    category: 'wallet',
    methods: ['GET'],
    path: '/api/open/v1/wallet',
    title: '获取个人钱包余额与佣金统计（只读）',
    paramsHint: '无参数；返回现金/赠金/授信/可用总额、穿仓标记、累计实扣消耗、推广返佣统计、单模型专属折扣与币种',
    description: '只读查询个人钱包资金三元组可用余额、历史消费汇总、推广佣金余额及生效中的单模型专属折扣。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/wallet" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'list_recharges',
    category: 'wallet',
    methods: ['GET'],
    path: '/api/open/v1/wallet/recharges',
    title: '查询钱包充值与账变记录（只读）',
    paramsHint: 'Query: page (默认 1), per_page (1..100), wallet_type (system|gift), recharge_type',
    description: '分页查询个人钱包充值订单与系统账变明细（时间按站点运营时区格式化，剥离自增主键 id）。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/wallet/recharges?page=1&per_page=20" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'list_tokens',
    category: 'tokens',
    methods: ['GET'],
    path: '/api/open/v1/tokens',
    title: '获取密钥列表（脱敏 · 同步控制台）',
    paramsHint: 'Query: kid, token_type (standard|model_source|system), is_active (0|1|2|3), keyword, include_playground_2026 (默认 1 同步页面)',
    description:
      '同步控制台密钥页完整数据（默认含系统专用密钥），返回 kid、脱敏 token_key、周期已用/限额、调用次数与状态原因。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/tokens?is_active=1" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'get_token',
    category: 'tokens',
    methods: ['GET'],
    path: '/api/open/v1/tokens/{kid}',
    title: '获取单个密钥详情（脱敏）',
    paramsHint: 'Path: kid（令牌唯一标识，如 086421）',
    description: '按令牌唯一标识 kid 查询限额配置、当期日/周/月/总计消耗与调用次数统计。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/tokens/086421" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'create_token',
    category: 'tokens',
    methods: ['POST'],
    path: '/api/open/v1/tokens',
    title: '创建新密钥',
    paramsHint:
      'JSON: name, token_type (standard 默认 | model_source), quota_limit, daily/weekly/monthly_quota_limit, usage_limit, rps/rpm_limit, allowed_models, allowed_ips, expires_at | expire_days, high_availability, is_active',
    description: '创建个人 API 密钥并指定密钥类型、总额度、周期额度、次数上限、限频、白名单与有效期（明文仅创建时返回一次）。',
    curlBuilder: (baseUrl) =>
      `curl -s -X POST "${baseUrl}/api/open/v1/tokens" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"name":"prod-key","token_type":"standard","quota_limit":200,"daily_quota_limit":50,"usage_limit":5000,"expire_days":30,"is_active":1}'`,
  },
  {
    id: 'update_token',
    category: 'tokens',
    methods: ['PUT', 'PATCH'],
    path: '/api/open/v1/tokens/{kid}',
    title: '修改密钥配置 / 额度与次数上限',
    paramsHint:
      'Path: kid（令牌唯一标识） · JSON: name, quota_limit, daily/weekly/monthly_quota_limit, usage_limit, rps/rpm_limit, allowed_models, allowed_ips, expires_at | expire_days, high_availability, is_active（额度/次数传 -1 或 null 取消限制）',
    description: '按令牌唯一标识 kid 增量修改密钥名称、总额度、日/周/月周期额度、使用次数上限、速率、模型/IP 限制与有效期。',
    curlBuilder: (baseUrl) =>
      `curl -s -X PUT "${baseUrl}/api/open/v1/tokens/086421" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"name":"prod-key-v2","quota_limit":500,"daily_quota_limit":50,"usage_limit":1000}'`,
  },
  {
    id: 'update_token_status',
    category: 'tokens',
    methods: ['PATCH', 'POST'],
    path: '/api/open/v1/tokens/{kid}/status',
    title: '快捷切换密钥启停',
    paramsHint: 'Path: kid（令牌唯一标识） · JSON: is_active (0|1) 或 enabled (true|false)',
    description: '按令牌唯一标识 kid 快速启用或停用指定个人 API 密钥。',
    curlBuilder: (baseUrl) =>
      `curl -s -X PATCH "${baseUrl}/api/open/v1/tokens/086421/status" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"is_active":0}'`,
  },
  {
    id: 'reset_token_usage',
    category: 'tokens',
    methods: ['POST'],
    path: '/api/open/v1/tokens/{kid}/reset-usage',
    title: '重置密钥已用额度 / 次数',
    paramsHint:
      'Path: kid（令牌唯一标识） · JSON/Query: target (all | total | daily | weekly | monthly | usage_count)',
    description: '按令牌唯一标识 kid 分维度清零已用额度或调用次数计数器，不影响账户钱包账单。',
    curlBuilder: (baseUrl) =>
      `curl -s -X POST "${baseUrl}/api/open/v1/tokens/086421/reset-usage" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"target":"all"}'`,
  },
  {
    id: 'delete_token',
    category: 'tokens',
    methods: ['DELETE'],
    path: '/api/open/v1/tokens/{kid}',
    title: '删除并销毁密钥',
    paramsHint: 'Path: kid（令牌唯一标识）',
    description: '按令牌唯一标识 kid 永久销毁指定个人 API 密钥（系统锁定专用密钥除外）。',
    curlBuilder: (baseUrl) =>
      `curl -s -X DELETE "${baseUrl}/api/open/v1/tokens/086421" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'reset_token_key',
    category: 'tokens',
    methods: ['POST'],
    path: '/api/open/v1/tokens/reset',
    title: '重置密钥（原地轮换）',
    paramsHint:
      'JSON/Query: kid（令牌唯一标识，如 086421）；响应强制 Cache-Control: no-store，限频 15 次/分钟',
    description:
      '按 kid 原地轮换指定个人 API 密钥（含 standard 与 model_source）的新密钥串并立即失效旧缓存，保留原 kid、额度/限频/白名单、启停状态与历史日志；新明文仅本次返回一次。',
    curlBuilder: (baseUrl) =>
      `curl -s -X POST "${baseUrl}/api/open/v1/tokens/reset" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"kid":"086421"}'`,
  },
  {
    id: 'verify_token',
    category: 'tokens',
    methods: ['POST'],
    path: '/api/open/v1/tokens/verify',
    title: '校验密钥归属与可用状态',
    paramsHint: 'JSON: api_key（待校验的大模型调用密钥 sk-...）；返回 exists、same_account、usable、reason 与脱敏 token 元数据',
    description:
      '校验指定调用密钥（含 standard 与 model_source）是否归属当前账户权限密钥同一账号，并返回当前可用性、到期时间与限额详情（绝不泄露其他账号密钥信息）。',
    curlBuilder: (baseUrl) =>
      `curl -s -X POST "${baseUrl}/api/open/v1/tokens/verify" \\\n  -H "Authorization: Bearer tb_acct_your_account_key" \\\n  -H "Content-Type: application/json" \\\n  -d '{"api_key":"sk-your_calling_api_key"}'`,
  },
  {
    id: 'list_logs',
    category: 'logs',
    methods: ['GET'],
    path: '/api/open/v1/logs',
    title: '查询全账户调用日志与统计（只读）',
    paramsHint:
      'Query: page, per_page (1..100), kid (按指定令牌筛选), model, status (success|fail|processing), status_code, action_type, log_id, task_id, start_date, end_date',
    description: '分页查询个人账户名下全部或指定 kid 令牌的大模型调用记录及 Token / 金额汇总统计。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/logs?page=1&per_page=20" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'list_task_logs',
    category: 'logs',
    methods: ['GET'],
    path: '/api/open/v1/task_logs',
    title: '查询全账户异步任务记录（只读）',
    paramsHint:
      'Query: page, per_page (1..100), kid (按指定令牌筛选), model, status, action_type, log_id, task_id, start_date, end_date',
    description: '分页查询个人账户名下视频/生图等异步任务的执行状态、耗时、费用与已完成产物预览地址。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/task_logs?page=1&per_page=20" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'list_models',
    category: 'models',
    methods: ['GET'],
    path: '/api/open/v1/models',
    title: '获取可用模型与定价折扣',
    paramsHint: 'Query: keyword, category, include_price_history (0|1), history_limit (1..50)',
    description: '获取当前账户可见模型列表（以 mid 唯一标识）、计费规则及实时生效折扣。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/models?include_price_history=0" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'list_price_history',
    category: 'models',
    methods: ['GET'],
    path: '/api/open/v1/models/price-history',
    title: '批量查询模型调价历史',
    paramsHint: 'Query: mid, mids (逗号分隔多个 mid), model_id, change_type (price|discount|all), limit (1..200)',
    description: '按模型唯一标识 mid 或筛选条件批量查询可见模型的历史定价与折扣变动记录。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/models/price-history?limit=20" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
  {
    id: 'get_model_price_history',
    category: 'models',
    methods: ['GET'],
    path: '/api/open/v1/models/{mid}/price-history',
    title: '查询单个模型调价历史',
    paramsHint: 'Path: mid (模型唯一标识，如 308750) · Query: change_type, limit (1..200)',
    description: '按模型唯一标识 mid 查询单个模型的调价与折扣变更明细。',
    curlBuilder: (baseUrl) =>
      `curl -s "${baseUrl}/api/open/v1/models/308750/price-history?limit=10" \\\n  -H "Authorization: Bearer tb_acct_your_account_key"`,
  },
];

const SiteAdvancedApiEndpointsTab: React.FC = () => {
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { message } = App.useApp();

  const [categoryFilter, setCategoryFilter] = useState<'all' | EndpointCategory>('all');
  const [keyword, setKeyword] = useState('');
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const siteOrigin = useMemo(
    () => (typeof window !== 'undefined' ? window.location.origin : ''),
    [],
  );

  const resolveFullUrl = (path: string) => (siteOrigin ? `${siteOrigin}${path}` : path);

  const handleCopy = async (text: string, copyId: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(copyId);
      message.success(`已复制${label}`);
      window.setTimeout(() => {
        setCopiedKey((curr) => (curr === copyId ? null : curr));
      }, 1500);
    } catch {
      message.error('复制失败，请手动复制');
    }
  };

  const filteredEndpoints = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return ENDPOINT_LIST.filter((item) => {
      if (categoryFilter !== 'all' && item.category !== categoryFilter) {
        return false;
      }
      if (!kw) return true;
      const fullUrl = siteOrigin ? `${siteOrigin}${item.path}` : item.path;
      return (
        fullUrl.toLowerCase().includes(kw) ||
        item.title.toLowerCase().includes(kw) ||
        item.description.toLowerCase().includes(kw) ||
        item.paramsHint.toLowerCase().includes(kw) ||
        item.methods.some((m) => m.toLowerCase().includes(kw))
      );
    });
  }, [categoryFilter, keyword, siteOrigin]);

  const accountCount = useMemo(
    () => ENDPOINT_LIST.filter((i) => i.category === 'account').length,
    [],
  );
  const walletCount = useMemo(
    () => ENDPOINT_LIST.filter((i) => i.category === 'wallet').length,
    [],
  );
  const tokenCount = useMemo(
    () => ENDPOINT_LIST.filter((i) => i.category === 'tokens').length,
    [],
  );
  const logCount = useMemo(
    () => ENDPOINT_LIST.filter((i) => i.category === 'logs').length,
    [],
  );
  const modelCount = useMemo(
    () => ENDPOINT_LIST.filter((i) => i.category === 'models').length,
    [],
  );

  const cardStyle: React.CSSProperties = {
    background: isLight ? '#fff' : '#141414',
    borderRadius: 8,
    border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
    padding: '14px 18px',
    marginBottom: 12,
  };

  const codePillStyle: React.CSSProperties = {
    display: 'inline-flex',
    alignItems: 'center',
    padding: '2px 8px',
    borderRadius: 5,
    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
    fontSize: 12,
    background: isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.06)',
    border: isLight ? '1px solid rgba(0, 0, 0, 0.08)' : '1px solid rgba(255, 255, 255, 0.1)',
    color: isLight ? '#18181b' : '#f4f4f5',
  };

  const columns: ColumnsType<AdvancedApiEndpointItem> = [
    {
      title: '请求方式',
      key: 'methods',
      width: 128,
      render: (_, record) => (
        <Space size={4} wrap>
          {record.methods.map((method) => (
            <Tag
              key={method}
              color={METHOD_TAG_COLORS[method] || 'default'}
              style={{
                margin: 0,
                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                fontWeight: 600,
                fontSize: 11.5,
              }}
            >
              {method}
            </Tag>
          ))}
        </Space>
      ),
    },
    {
      title: '完整请求路径',
      key: 'path',
      width: '36%',
      render: (_, record) => {
        const fullUrl = resolveFullUrl(record.path);
        return (
          <code
            onClick={() => void handleCopy(fullUrl, `url-${record.id}`, '完整请求路径')}
            title="点击复制完整请求路径"
            style={{
              display: 'inline-block',
              maxWidth: '100%',
              wordBreak: 'break-all',
              padding: '3px 8px',
              borderRadius: 6,
              cursor: 'pointer',
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
              fontSize: 12.5,
              background: isLight ? 'rgba(24, 24, 27, 0.045)' : 'rgba(255, 255, 255, 0.065)',
              border: isLight
                ? '1px solid rgba(24, 24, 27, 0.08)'
                : '1px solid rgba(255, 255, 255, 0.1)',
              color: isLight ? '#111827' : '#f4f4f5',
            }}
          >
            {fullUrl}
          </code>
        );
      },
    },
    {
      title: '接口说明',
      key: 'title',
      render: (_, record) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <Space size={6} align="center">
            <Text strong style={{ fontSize: 13.5, color: isLight ? '#1f2937' : '#f4f4f5' }}>
              {record.title}
            </Text>
            <Tooltip title={record.paramsHint}>
              <InfoCircleOutlined
                style={{
                  fontSize: 12,
                  color: isLight ? 'rgba(0,0,0,0.38)' : 'rgba(255,255,255,0.4)',
                  cursor: 'help',
                }}
              />
            </Tooltip>
          </Space>
          <Text
            style={{
              fontSize: 12.5,
              color: isLight ? 'rgba(0,0,0,0.62)' : 'rgba(255,255,255,0.68)',
            }}
          >
            {record.description}
          </Text>
        </div>
      ),
    },
    {
      title: '操作',
      key: 'action',
      width: 84,
      align: 'center',
      render: (_, record) => {
        const fullUrl = resolveFullUrl(record.path);
        const curlSample = record.curlBuilder(siteOrigin || 'https://your-domain.com');
        const urlCopied = copiedKey === `btn-url-${record.id}`;
        const curlCopied = copiedKey === `btn-curl-${record.id}`;
        return (
          <Space size={2}>
            <Tooltip title="复制完整请求路径">
              <Button
                type="text"
                size="small"
                icon={urlCopied ? <CheckOutlined style={{ color: '#52c41a' }} /> : <CopyOutlined />}
                onClick={() => void handleCopy(fullUrl, `btn-url-${record.id}`, '完整请求路径')}
              />
            </Tooltip>
            <Tooltip title="复制 cURL 示例">
              <Button
                type="text"
                size="small"
                icon={
                  curlCopied ? <CheckOutlined style={{ color: '#52c41a' }} /> : <CodeOutlined />
                }
                onClick={() => void handleCopy(curlSample, `btn-curl-${record.id}`, ' cURL 调用示例')}
              />
            </Tooltip>
          </Space>
        );
      },
    },
  ];

  return (
    <div style={{ width: '100%' }}>
      {/* 精简接入提示条 */}
      <div
        style={{
          ...cardStyle,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          <Text
            style={{
              fontSize: 12.5,
              color: isLight ? 'rgba(0,0,0,0.62)' : 'rgba(255,255,255,0.65)',
            }}
          >
            控制台「设置 → 高级接口」签发密钥（<Text code>tb_acct_***</Text>，开启 2FA 时需先绑定启用），鉴权头二选一：
          </Text>
          <span style={codePillStyle}>Authorization: Bearer tb_acct_***</span>
          <span style={codePillStyle}>X-Account-Api-Key: tb_acct_***</span>
        </div>

        <Button
          size="small"
          icon={<BookOutlined />}
          href="/docs/system-advanced-api/advanced-api-tokens"
          target="_blank"
          rel="noopener noreferrer"
        >
          查看在线接口文档
        </Button>
      </div>

      {/* 接口列表 */}
      <div style={{ ...cardStyle, marginBottom: 0 }}>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 12,
            flexWrap: 'wrap',
            marginBottom: 12,
          }}
        >
          <Segmented
            value={categoryFilter}
            onChange={(val) => setCategoryFilter(val as 'all' | EndpointCategory)}
            options={[
              { label: `全部 (${ENDPOINT_LIST.length})`, value: 'all' },
              { label: `用户信息 (${accountCount})`, value: 'account' },
              { label: `钱包信息 (${walletCount})`, value: 'wallet' },
              { label: `令牌管理 (${tokenCount})`, value: 'tokens' },
              { label: `日志与任务 (${logCount})`, value: 'logs' },
              { label: `模型与定价 (${modelCount})`, value: 'models' },
            ]}
          />

          <Input
            allowClear
            prefix={<SearchOutlined style={{ opacity: 0.45 }} />}
            placeholder="搜索路径、名称或参数..."
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            style={{ width: 240 }}
          />
        </div>

        <Table<AdvancedApiEndpointItem>
          rowKey="id"
          columns={columns}
          dataSource={filteredEndpoints}
          pagination={false}
          size="small"
          scroll={{ x: 'max-content' }}
        />
      </div>
    </div>
  );
};

export default SiteAdvancedApiEndpointsTab;
