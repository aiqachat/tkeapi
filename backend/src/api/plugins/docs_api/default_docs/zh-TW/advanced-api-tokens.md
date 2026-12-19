# 權杖管理（進階介面API）

使用 **帳戶權限金鑰** 以程式化方式管理您個人名下的 API 權杖，支援查詢清單與詳情、建立新權杖（支援指定金鑰類型）、修改額度/次數/有效期限/模型與 IP 限制、啟停狀態、清零已用額度、原地重設金鑰以及刪除權杖。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}/api/open/v1`
> - **驗證請求標頭（三選一）**：`Authorization: Bearer <your_account_key>`、`X-Account-Api-Key: <your_account_key>` 或 `X-Api-Key: <your_account_key>`
> - **權杖識別與脫敏**：每把權杖的唯一路徑識別為 `kid`（如 `086421`）；所有金鑰的完整明文 `token_key` 僅在 **建立成功** 或 **重設金鑰** 回應中回傳一次（回應強制 `Cache-Control: no-store`），其餘介面均回傳脫敏格式（如 `sk-9xA2****kP8Q`）
> - **時間與併發**：時間欄位統一依 **站點營運時區** 輸出；介面受頻率與併發限制保護，超限時回傳 HTTP `429`

---

### 1. 取得金鑰清單

取得目前帳戶名下的個人 API 金鑰清單，包含即時週期用量、呼叫次數與不可用原因，與主控台「權杖管理」頁面資料保持一致。

* **路徑**：`GET /api/open/v1/tokens`
* **查詢參數 (Query)**：

| 參數名 | 類型 | 預設值 | 說明 |
| :--- | :--- | :--- | :--- |
| `include_playground_2026` | `integer` | `1` | 是否包含系統專用金鑰（`1` 包含，`0` 僅回傳常規金鑰） |
| `kid` | `string` | 無 | 依權杖 `kid` 精確篩選（如 `086421`） |
| `token_type` | `string` | 全部 | 依金鑰類型篩選：`standard`（常規金鑰）、`model_source`（TKEAPI 模型源外掛專用金鑰）、`system`（系統內建專用金鑰） |
| `is_active` | `integer` | 全部 | 依狀態篩選：`1` 啟用、`0` 手動停用、`2` 隨帳號停用、`3` 超 30 天閒置自動關閉 |
| `keyword` | `string` | 無 | 依金鑰名稱或 `kid` 關鍵字模糊過濾 |

* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/tokens?is_active=1" \
  -H "Authorization: Bearer <your_account_key>"
```

* **回應範例**：

```json
{
  "data": [
    {
      "team_id": 0,
      "kid": "086421",
      "name": "production-app",
      "token_key": "sk-9xA2****kP8Q",
      "quota_limit": 500.0,
      "quota_used": 12.45,
      "daily_quota_limit": 50.0,
      "daily_quota_used": 1.8,
      "current_daily_quota_used": 1.8,
      "weekly_quota_limit": -1.0,
      "weekly_quota_used": 6.2,
      "current_weekly_quota_used": 6.2,
      "monthly_quota_limit": 200.0,
      "monthly_quota_used": 12.45,
      "current_monthly_quota_used": 12.45,
      "usage_limit": 10000,
      "usage_used": 318,
      "rps_limit": 10,
      "rpm_limit": 300,
      "allowed_models": "[\"gpt-4o\",\"claude-sonnet-4-6\"]",
      "allowed_ips": "192.168.1.0/24",
      "only_playground": 0,
      "only_playground_2026": 0,
      "token_type": "standard",
      "high_availability": 1,
      "is_active": 1,
      "unavailable_reason": null,
      "last_reset_day": "2026-11-15",
      "last_reset_week": "2026-46",
      "last_reset_month": "2026-11",
      "expires_at": "2026-12-31 23:59:59 (UTC+8)",
      "last_used_at": "2026-11-15 10:12:00 (UTC+8)",
      "created_at": "2026-11-10 16:00:00 (UTC+8)",
      "updated_at": "2026-11-15 09:30:00 (UTC+8)"
    }
  ],
  "total": 1
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `data` | `array` | 權杖物件清單（單一權杖詳情/建立/修改/啟停/重設介面直接回傳單一權杖物件） |
| `kid` | `string` | 權杖唯一編號（如 `086421`），用於後續單權杖路徑參數 `{kid}` |
| `name` | `string` | 權杖名稱 |
| `token_type` | `string` | 金鑰類型：`standard`（常規 API 金鑰）、`model_source`（TKEAPI 模型源外掛專用金鑰）、`system`（系統內建專用金鑰） |
| `token_key` | `string` | 脫敏金鑰字串（僅建立與重設金鑰介面回傳一次完整明文） |
| `quota_limit` / `quota_used` | `number` | 總消費額度上限（`-1` 為不限）與累計已用總額度 |
| `daily_quota_limit` / `weekly_quota_limit` / `monthly_quota_limit` | `number` | 自然日/週/月額度上限（`-1` 為不限） |
| `current_daily_quota_used` / `current_weekly_quota_used` / `current_monthly_quota_used` | `number` | 目前自然日/週/月即時已用額度（跨週期自動歸零） |
| `usage_limit` / `usage_used` | `integer` | 總呼叫次數上限（`-1` 為不限）與累計呼叫次數 |
| `rps_limit` / `rpm_limit` | `integer` | 每秒/每分鐘請求速率上限（`0` 為不限） |
| `allowed_models` | `string` | 允許呼叫的模型 ID 白名單 JSON 陣列字串（空字串表示不限） |
| `allowed_ips` | `string` | 允許來源 IP / CIDR 白名單（英文逗號分隔，空字串表示不限） |
| `high_availability` | `integer` | 高可用模式開關（`1` 開啟，`0` 關閉） |
| `is_active` | `integer` | 權杖狀態（`1` 啟用、`0` 手動停用、`2` 隨帳號停用、`3` 閒置自動關閉） |
| `unavailable_reason` | `string \| null` | 啟用但目前不可呼叫時的原因（`arrears` / `no_funds` / `expired` / `quota_total` / `quota_daily` / `quota_weekly` / `quota_monthly` / `quota_count`），正常時為 `null` |
| `expires_at` / `last_used_at` / `created_at` / `updated_at` | `string \| null` | 到期時間、最近使用時間、建立時間與更新時間（依站點營運時區格式化） |
| `total` | `integer` | 符合篩選條件的權杖總數 |

---

### 2. 取得單一金鑰詳情

依權杖唯一編號 `kid` 查詢單把金鑰的完整設定、即時週期用量與呼叫次數統計（回傳結構同第 1 節單筆權杖物件）。

* **路徑**：`GET /api/open/v1/tokens/{kid}`
* **路徑參數**：`kid` — 權杖唯一編號（如 `086421`）
* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/tokens/086421" \
  -H "Authorization: Bearer <your_account_key>"
```

---

### 3. 建立新金鑰

建立新的個人 API 金鑰。建立成功時回應中的 `token_key` 回傳完整明文（僅回傳這一次，請妥善保存）。

* **路徑**：`POST /api/open/v1/tokens`
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `name` | `string` | 否 | 金鑰名稱（`standard` 預設 `default`，`model_source` 預設 `TKEAPI模型源`，最多 24 字元，僅支援字母、數字、空格、`_` 與 `-`） |
| `token_type` | `string` | 否 | 金鑰類型：`standard`（預設，常規 API 金鑰）或 `model_source`（TKEAPI 模型源外掛專用金鑰，中繼呼叫需攜帶 `X-Tkeapi-Model-Source: 1`，明文僅本次回傳一次且不可於主控台再次查看） |
| `quota_limit` | `number \| null` | 否 | 總消費額度上限，`-1`、`null` 或不傳為不限 |
| `daily_quota_limit` | `number \| null` | 否 | 每日消費額度上限，`-1` 或 `null` 為不限 |
| `weekly_quota_limit` | `number \| null` | 否 | 每週消費額度上限，`-1` 或 `null` 為不限 |
| `monthly_quota_limit` | `number \| null` | 否 | 每月消費額度上限，`-1` 或 `null` 為不限 |
| `usage_limit` | `integer \| null` | 否 | 總呼叫次數上限，`-1` 或 `null` 為不限 |
| `rps_limit` | `integer \| null` | 否 | 每秒請求速率上限 (RPS)，`0` 或 `null` 為不限 |
| `rpm_limit` | `integer \| null` | 否 | 每分鐘請求速率上限 (RPM)，`0` 或 `null` 為不限 |
| `allowed_models` | `string[] \| null` | 否 | 允許呼叫的模型 ID 清單，空或 `null` 表示不限 |
| `allowed_ips` | `string \| null` | 否 | 允許來源 IP / CIDR（英文逗號分隔） |
| `expires_at` | `string \| null` | 否 | 絕對過期時間（支援 `YYYY-MM-DD HH:mm:ss`、`YYYY-MM-DD` 或 ISO 8601）；傳 `""` 為長期有效 |
| `expire_days` | `integer` | 否 | 相對目前時間的有效天數（如 `30`，不可與非空 `expires_at` 同時傳入） |
| `high_availability` | `integer` | 否 | 高可用模式開關：`1` 開啟（預設），`0` 關閉 |
| `is_active` | `integer` | 否 | 初始狀態：`1` 啟用（預設），`0` 停用 |

* **呼叫範例 (Curl)**：

```bash
curl -s -X POST "https://{{domain}}/api/open/v1/tokens" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{
    "name": "backend-worker-01",
    "token_type": "standard",
    "quota_limit": 200.0,
    "daily_quota_limit": 25.0,
    "weekly_quota_limit": 100.0,
    "monthly_quota_limit": 200.0,
    "usage_limit": 5000,
    "rps_limit": 5,
    "rpm_limit": 120,
    "allowed_models": ["gpt-4o", "gemini-2.5-flash"],
    "allowed_ips": "203.0.113.10,10.0.0.0/8",
    "expire_days": 30,
    "is_active": 1
  }'

# 建立 TKEAPI 模型源外掛專用呼叫金鑰（token_type = "model_source"）
curl -s -X POST "https://{{domain}}/api/open/v1/tokens" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{
    "name": "TKEAPI模型源-node01",
    "token_type": "model_source",
    "quota_limit": -1,
    "is_active": 1
  }'
```

---

### 4. 修改既有金鑰

增量更新既有金鑰的設定（僅傳入需更新的欄位，未傳欄位維持不變；回傳物件中 `token_key` 維持脫敏）。

* **路徑**：`PUT /api/open/v1/tokens/{kid}` 或 `PATCH /api/open/v1/tokens/{kid}`
* **路徑參數**：`kid` — 權杖唯一編號
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `name` | `string` | 否 | 金鑰名稱（最多 24 字元） |
| `quota_limit` | `number \| null` | 否 | 總消費額度上限；傳 `-1` 或 `null` 取消限制 |
| `daily_quota_limit` | `number \| null` | 否 | 每日消費額度上限；傳 `-1` 或 `null` 取消限制 |
| `weekly_quota_limit` | `number \| null` | 否 | 每週消費額度上限；傳 `-1` 或 `null` 取消限制 |
| `monthly_quota_limit` | `number \| null` | 否 | 每月消費額度上限；傳 `-1` 或 `null` 取消限制 |
| `usage_limit` | `integer \| null` | 否 | 總呼叫次數上限；傳 `-1` 或 `null` 取消限制 |
| `rps_limit` | `integer \| null` | 否 | 每秒請求速率上限 (RPS)；傳 `0` 或 `null` 取消限制 |
| `rpm_limit` | `integer \| null` | 否 | 每分鐘請求速率上限 (RPM)；傳 `0` 或 `null` 取消限制 |
| `allowed_models` | `string[]` | 否 | 允許呼叫的模型 ID 清單；傳 `[]` 取消模型限制 |
| `allowed_ips` | `string` | 否 | 允許來源 IP / CIDR（英文逗號分隔）；傳 `""` 清空白名單 |
| `expires_at` | `string \| null` | 否 | 絕對過期時間；傳 `""`、`null` 或 `"permanent"` 改為長期有效 |
| `expire_days` | `integer` | 否 | 自目前時刻起順延的有效天數（`1..36500`，不可與非空 `expires_at` 同時傳入） |
| `high_availability` | `integer` | 否 | 高可用模式開關：`1` 開啟，`0` 關閉 |
| `is_active` | `integer` | 否 | 啟停狀態：`1` 啟用，`0` 停用（`standard` 與 `model_source` 金鑰支援修改全部欄位；系統內建單把金鑰 `創作中心2026`、`行動端APP` 僅允許修改此欄位） |

* **呼叫範例 (Curl)**：

```bash
curl -s -X PATCH "https://{{domain}}/api/open/v1/tokens/086421" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{
    "quota_limit": 1000.0,
    "daily_quota_limit": 80.0,
    "weekly_quota_limit": 300.0,
    "monthly_quota_limit": null,
    "usage_limit": 5000,
    "expires_at": "2027-06-30 23:59:59"
  }'
```

---

### 5. 快捷切換金鑰啟停狀態

快速啟用或停用指定金鑰，無需提交完整設定。

* **路徑**：`PATCH /api/open/v1/tokens/{kid}/status` 或 `POST /api/open/v1/tokens/{kid}/status`
* **路徑參數**：`kid` — 權杖唯一編號
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `is_active` | `integer` | 否 | `1` 啟用，`0` 停用（與 `enabled` 二選一） |
| `enabled` | `boolean` | 否 | `true` 啟用，`false` 停用（與 `is_active` 二選一） |

* **呼叫範例 (Curl)**：

```bash
curl -s -X PATCH "https://{{domain}}/api/open/v1/tokens/086421/status" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{"is_active": 0}'
```

---

### 6. 清空金鑰已用額度與次數

依指定維度清零金鑰的已用額度或呼叫次數計數器（不影響帳戶錢包真實帳單）。

* **路徑**：`POST /api/open/v1/tokens/{kid}/reset-usage`
* **路徑參數**：`kid` — 權杖唯一編號
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `target` | `string` | 否 | 清零維度：`all`（預設，全部清零）、`total`、`daily`、`weekly`、`monthly`、`usage_count`（亦支援作為 Query 參數傳入） |

* **呼叫範例 (Curl)**：

```bash
curl -s -X POST "https://{{domain}}/api/open/v1/tokens/086421/reset-usage" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{"target": "daily"}'
```

---

### 7. 刪除金鑰

永久刪除指定個人金鑰（含 `standard` 與 `model_source` 類型），刪除後立即失效且無法復原（系統內建單把金鑰 `創作中心2026`、`行動端APP` 除外）。

* **路徑**：`DELETE /api/open/v1/tokens/{kid}`
* **路徑參數**：`kid` — 權杖唯一編號
* **呼叫範例 (Curl)**：

```bash
curl -s -X DELETE "https://{{domain}}/api/open/v1/tokens/086421" \
  -H "Authorization: Bearer <your_account_key>"
```

* **回應範例**：

```json
{
  "success": true,
  "kid": "086421",
  "message": "Token deleted successfully"
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `success` | `boolean` | 是否刪除成功 |
| `kid` | `string` | 已刪除權杖的編號 |
| `message` | `string` | 操作結果說明 |

---

### 8. 重設金鑰（原地輪換）

依權杖唯一編號 `kid` 原地輪換既有金鑰的 `token_key`：產生全新 `sk-...` 金鑰材料並立即失效舊金鑰的額度、限流與閘道驗證快取，同時完整保留原權杖的 `kid`、名稱、類型、額度/限頻/白名單設定、啟停狀態與歷史呼叫日誌關聯。

> [!NOTE]
> - **適用範圍**：支援所有個人常規金鑰（`standard`）與 TKEAPI 模型源專用金鑰（`model_source`）；系統內建單把專用金鑰（`創作中心2026`、`行動端APP`）不支援重設。
> - **一次明文與限頻**：新產生的完整明文 `token_key` 僅在本次回應中回傳一次，回應標頭強制攜帶 `Cache-Control: no-store`，請立即妥善保存；單帳號限頻 **15 次/分鐘**（超限回傳 HTTP `429`）。

* **路徑**：`POST /api/open/v1/tokens/reset`
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `kid` | `string` | 是 | 要重設的權杖唯一編號（如 `086421`，亦支援作為 Query 參數傳入） |

* **呼叫範例 (Curl)**：

```bash
curl -s -X POST "https://{{domain}}/api/open/v1/tokens/reset" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{"kid": "086421"}'
```

* **回應範例**：

```json
{
  "team_id": 0,
  "kid": "086421",
  "name": "production-app",
  "token_key": "sk-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
  "token_type": "standard",
  "quota_limit": 500.0,
  "quota_used": 12.45,
  "daily_quota_limit": 50.0,
  "daily_quota_used": 1.8,
  "current_daily_quota_used": 1.8,
  "weekly_quota_limit": -1.0,
  "weekly_quota_used": 6.2,
  "current_weekly_quota_used": 6.2,
  "monthly_quota_limit": 200.0,
  "monthly_quota_used": 12.45,
  "current_monthly_quota_used": 12.45,
  "usage_limit": 10000,
  "usage_used": 318,
  "rps_limit": 10,
  "rpm_limit": 300,
  "allowed_models": "[\"gpt-4o\",\"claude-sonnet-4-6\"]",
  "allowed_ips": "192.168.1.0/24",
  "only_playground": 0,
  "only_playground_2026": 0,
  "high_availability": 1,
  "is_active": 1,
  "unavailable_reason": null,
  "last_reset_day": "2026-11-15",
  "last_reset_week": "2026-46",
  "last_reset_month": "2026-11",
  "expires_at": "2026-12-31 23:59:59 (UTC+8)",
  "last_used_at": "2026-11-15 10:12:00 (UTC+8)",
  "created_at": "2026-11-10 16:00:00 (UTC+8)",
  "updated_at": "2026-11-15 11:00:00 (UTC+8)"
}
```

* **回傳欄位說明**：與第 1 節單筆權杖物件一致，其中 `token_key` 在本次回應中回傳輪換後的完整新明文（僅此一次）。

---

### 9. 驗證金鑰歸屬與可用狀態

驗證傳入的大模型呼叫金鑰（`sk-...`）是否歸屬目前帳戶權限金鑰同一帳號，並回傳該金鑰的即時可用性、限額用量與脫敏元資料（絕不洩露其他帳號的任何權杖資訊，單帳號限頻 **60 次/分鐘**）。

* **路徑**：`POST /api/open/v1/tokens/verify`
* **請求主體參數 (JSON)**：

| 參數名 | 類型 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `api_key` | `string` | 是 | 待驗證的大模型呼叫 API 金鑰（如 `sk-...`，自動剝離可選 `Bearer ` 前綴） |

* **呼叫範例 (Curl)**：

```bash
curl -s -X POST "https://{{domain}}/api/open/v1/tokens/verify" \
  -H "Authorization: Bearer <your_account_key>" \
  -H "Content-Type: application/json" \
  -d '{"api_key": "sk-your_calling_api_key"}'
```

* **回應範例**：

```json
{
  "exists": true,
  "same_account": true,
  "usable": true,
  "reason": "",
  "token": {
    "kid": "086421",
    "name": "TKEAPI模型源-node01",
    "token_type": "model_source",
    "is_active": 1,
    "expires_at": null,
    "quota_limit": -1.0,
    "quota_used": 12.45,
    "daily_quota_limit": -1.0,
    "daily_quota_used": 1.8,
    "weekly_quota_limit": -1.0,
    "weekly_quota_used": 6.2,
    "monthly_quota_limit": -1.0,
    "monthly_quota_used": 12.45,
    "usage_limit": -1,
    "usage_used": 318,
    "allowed_models": [],
    "allowed_ips": "",
    "rpm_limit": 0,
    "rps_limit": 0,
    "key_masked": "sk-9xA2****kP8Q"
  }
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `exists` | `boolean` | 是否在目前帳號下找到該金鑰 |
| `same_account` | `boolean` | 該金鑰是否歸屬目前帳戶權限金鑰同一個人帳號 |
| `usable` | `boolean` | 該金鑰目前是否可正常呼叫（同時滿足已啟用、未過期、額度/次數未耗盡，且為 `standard` 或 `model_source` 類型） |
| `reason` | `string` | 不可用或未命中時的具體原因說明，可用時為空字串 `""` |
| `token` | `object \| null` | 命中時回傳該金鑰的脫敏設定與當期用量摘要（未命中時為 `null`） |
