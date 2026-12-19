# 令牌配额与信息（基础接口API）

使用 **API 调用令牌（`sk-xxx`）** 查询当前令牌自身的实时配额、周期消耗、调用次数与访问控制配置。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **鉴权请求头**：`Authorization: Bearer sk-your_api_token`（同时兼容 `x-api-key`、`x-goog-api-key`）
> - **限额约定**：总额度、周期额度与次数上限返回 `-1` 表示不限制；`rps_limit` / `rpm_limit` 返回 `0` 表示不限制

---

### 1. 查询当前令牌配额与配置详情

实时读取当前 `sk-xxx` 令牌的基础信息、速率与白名单策略，以及总额度、自然日/自然周/自然月周期配额与调用次数使用情况。

* **路径**：`GET /v1/balance`
* **查询参数 (Query)**：无
* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/balance" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **响应示例**：

```json
{
  "success": true,
  "kid": "086421",
  "name": "生产业务子密钥",
  "token_key": "sk-aB12cD34****xY89zW",
  "is_active": 1,
  "high_availability": 1,
  "rps_limit": 10,
  "rpm_limit": 300,
  "allowed_models": ["gpt-4o", "claude-sonnet-4-20250514"],
  "allowed_ips": "203.0.113.10,10.0.0.0/8",
  "quota_limit": 1000.0,
  "remain_balance": 985.42,
  "used_balance": 14.58,
  "unlimited_quota": false,
  "daily_quota_limit": 100.0,
  "daily_used_balance": 4.2,
  "daily_remain_balance": 95.8,
  "unlimited_daily_quota": false,
  "weekly_quota_limit": -1.0,
  "weekly_used_balance": 14.58,
  "weekly_remain_balance": -1.0,
  "unlimited_weekly_quota": true,
  "monthly_quota_limit": -1.0,
  "monthly_used_balance": 14.58,
  "monthly_remain_balance": -1.0,
  "unlimited_monthly_quota": true,
  "usage_limit": 5000,
  "usage_used": 120,
  "remain_count": 4880,
  "unlimited_count": false,
  "expires_at": "2026-12-31 23:59:59 (UTC+8)",
  "last_used_at": "2026-11-29 21:30:00 (UTC+8)",
  "created_at": "2026-11-01 10:00:00 (UTC+8)"
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `success` | `boolean` | 请求是否成功（成功时为 `true`） |
| `kid` | `string` | 当前令牌唯一编号（如 `086421`） |
| `name` | `string` | 令牌名称 |
| `token_key` | `string` | 首尾脱敏后的令牌密钥（如 `sk-aB12cD34****xY89zW`） |
| `is_active` | `integer` | 令牌状态（`1` 启用，`0` 手动禁用，`2` 随账号禁用，`3` 闲置自动关闭） |
| `high_availability` | `integer` | 高可用模式开关（`1` 开启，`0` 关闭） |
| `rps_limit` | `integer` | 每秒请求速率上限（RPS，`0` 表示不限制） |
| `rpm_limit` | `integer` | 每分钟请求速率上限（RPM，`0` 表示不限制） |
| `allowed_models` | `string[]` | 允许调用的模型 ID 白名单列表（空数组 `[]` 表示不限制） |
| `allowed_ips` | `string` | 允许来源 IP / CIDR 白名单（英文逗号分隔，空字符串表示不限制） |
| `quota_limit` | `number` | 令牌总额度上限（`-1` 表示不限制） |
| `remain_balance` | `number` | 令牌剩余可用总额度（不限制时为 `-1`） |
| `used_balance` | `number` | 令牌累计已用总额度 |
| `unlimited_quota` | `boolean` | 是否为无限总额度（`true` 表示不限制） |
| `daily_quota_limit` | `number` | 自然日额度上限（`-1` 表示不限制） |
| `daily_used_balance` | `number` | 当前自然日已用额度 |
| `daily_remain_balance` | `number` | 当前自然日剩余额度（不限制时为 `-1`） |
| `unlimited_daily_quota` | `boolean` | 是否不限制每日额度 |
| `weekly_quota_limit` | `number` | 自然周额度上限（`-1` 表示不限制） |
| `weekly_used_balance` | `number` | 当前自然周已用额度 |
| `weekly_remain_balance` | `number` | 当前自然周剩余额度（不限制时为 `-1`） |
| `unlimited_weekly_quota` | `boolean` | 是否不限制每周额度 |
| `monthly_quota_limit` | `number` | 自然月额度上限（`-1` 表示不限制） |
| `monthly_used_balance` | `number` | 当前自然月已用额度 |
| `monthly_remain_balance` | `number` | 当前自然月剩余额度（不限制时为 `-1`） |
| `unlimited_monthly_quota` | `boolean` | 是否不限制每月额度 |
| `usage_limit` | `integer` | 总调用次数上限（`-1` 表示不限制） |
| `usage_used` | `integer` | 累计已调用次数 |
| `remain_count` | `integer` | 剩余可用调用次数（不限制时为 `-1`） |
| `unlimited_count` | `boolean` | 是否不限制调用次数 |
| `expires_at` | `string \| null` | 过期时间（按站点运营时区格式化；长期有效时为 `null`） |
| `last_used_at` | `string \| null` | 最近一次使用时间（尚未使用时为 `null`） |
| `created_at` | `string` | 令牌创建时间（按站点运营时区格式化） |
