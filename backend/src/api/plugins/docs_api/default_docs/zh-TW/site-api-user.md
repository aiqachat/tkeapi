# 權杖配額與資訊（基礎介面API）

使用 **API 呼叫權杖（`sk-xxx`）** 查詢目前權杖自身的即時配額、週期消耗、呼叫次數與存取控制設定。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **驗證請求標頭**：`Authorization: Bearer sk-your_api_token`（同時相容 `x-api-key`、`x-goog-api-key`）
> - **限額約定**：總額度、週期額度與次數上限回傳 `-1` 表示不限制；`rps_limit` / `rpm_limit` 回傳 `0` 表示不限制

---

### 1. 查詢目前權杖配額與設定詳情

即時讀取目前 `sk-xxx` 權杖的基礎資訊、速率與白名單策略，以及總額度、自然日/自然週/自然月週期配額與呼叫次數使用情況。

* **路徑**：`GET /v1/balance`
* **查詢參數 (Query)**：無
* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/balance" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **回應範例**：

```json
{
  "success": true,
  "kid": "086421",
  "name": "生產業務子金鑰",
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

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `success` | `boolean` | 請求是否成功（成功時為 `true`） |
| `kid` | `string` | 目前權杖唯一編號（如 `086421`） |
| `name` | `string` | 權杖名稱 |
| `token_key` | `string` | 首尾脫敏後的權杖金鑰（如 `sk-aB12cD34****xY89zW`） |
| `is_active` | `integer` | 權杖狀態（`1` 啟用，`0` 手動停用，`2` 隨帳號停用，`3` 閒置自動關閉） |
| `high_availability` | `integer` | 高可用模式開關（`1` 開啟，`0` 關閉） |
| `rps_limit` | `integer` | 每秒請求速率上限（RPS，`0` 表示不限制） |
| `rpm_limit` | `integer` | 每分鐘請求速率上限（RPM，`0` 表示不限制） |
| `allowed_models` | `string[]` | 允許呼叫的模型 ID 白名單清單（空陣列 `[]` 表示不限制） |
| `allowed_ips` | `string` | 允許來源 IP / CIDR 白名單（英文逗號分隔，空字串表示不限制） |
| `quota_limit` | `number` | 權杖總額度上限（`-1` 表示不限制） |
| `remain_balance` | `number` | 權杖剩餘可用總額度（不限制時為 `-1`） |
| `used_balance` | `number` | 權杖累計已用總額度 |
| `unlimited_quota` | `boolean` | 是否為無限總額度（`true` 表示不限制） |
| `daily_quota_limit` | `number` | 自然日額度上限（`-1` 表示不限制） |
| `daily_used_balance` | `number` | 目前自然日已用額度 |
| `daily_remain_balance` | `number` | 目前自然日剩餘額度（不限制時為 `-1`） |
| `unlimited_daily_quota` | `boolean` | 是否不限制每日額度 |
| `weekly_quota_limit` | `number` | 自然週額度上限（`-1` 表示不限制） |
| `weekly_used_balance` | `number` | 目前自然週已用額度 |
| `weekly_remain_balance` | `number` | 目前自然週剩餘額度（不限制時為 `-1`） |
| `unlimited_weekly_quota` | `boolean` | 是否不限制每週額度 |
| `monthly_quota_limit` | `number` | 自然月額度上限（`-1` 表示不限制） |
| `monthly_used_balance` | `number` | 目前自然月已用額度 |
| `monthly_remain_balance` | `number` | 目前自然月剩餘額度（不限制時為 `-1`） |
| `unlimited_monthly_quota` | `boolean` | 是否不限制每月額度 |
| `usage_limit` | `integer` | 總呼叫次數上限（`-1` 表示不限制） |
| `usage_used` | `integer` | 累計已呼叫次數 |
| `remain_count` | `integer` | 剩餘可用呼叫次數（不限制時為 `-1`） |
| `unlimited_count` | `boolean` | 是否不限制呼叫次數 |
| `expires_at` | `string \| null` | 到期時間（依站點營運時區格式化；長期有效時為 `null`） |
| `last_used_at` | `string \| null` | 最近一次使用時間（尚未使用時為 `null`） |
| `created_at` | `string` | 權杖建立時間（依站點營運時區格式化） |
