# 日誌與任務（進階介面API）

使用 **帳戶權限金鑰** 唯讀查詢目前個人帳戶名下全部權杖或指定 `kid` 權杖的大模型呼叫日誌、Token 與費用彙總統計，以及影片/影像等非同步任務的執行紀錄。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}/api/open/v1`
> - **驗證請求標頭（三選一）**：`Authorization: Bearer <your_account_key>`、`X-Account-Api-Key: <your_account_key>` 或 `X-Api-Key: <your_account_key>`
> - **分頁與限頻**：線上翻頁最多支援前 `20,000` 筆紀錄；`/logs` 限頻 `30 次/分鐘`，`/task_logs` 限頻 `60 次/分鐘`；時間欄位統一依 **站點營運時區** 輸出

---

### 1. 查詢全帳戶呼叫日誌

分頁查詢個人帳戶名下全部或指定 `kid` 權杖的大模型呼叫紀錄。彙總統計欄位（`total_cost`、`success_count`、`total_tokens` 等）僅在首頁 `page=1` 計算回傳（未傳 `start_date` 時預設聚合近 30 個自然日），`page > 1` 時統計欄位回傳 `0`。

* **路徑**：`GET /api/open/v1/logs`
* **查詢參數 (Query)**：

| 參數名 | 類型 | 預設值 | 說明 |
| :--- | :--- | :--- | :--- |
| `page` | `integer` | `1` | 頁碼（從 `1` 開始） |
| `per_page` | `integer` | `20` | 每頁筆數（範圍 `1..100`） |
| `kid` | `string` | 全部 | 依權杖唯一編號 `kid` 篩選指定權杖的日誌（相容別名 `token_kid`） |
| `model` | `string` | 全部 | 依模型 ID 關鍵字模糊篩選（如 `gpt-4o`） |
| `status` | `string` | 全部 | 依狀態篩選：`success`（成功）、`fail`（失敗）、`processing`（處理中） |
| `status_code` | `integer` | 全部 | 依精確 HTTP 狀態碼篩選（如 `200`、`429`） |
| `action_type` | `string` | 全部 | 依模態類型篩選：`chat`、`image`、`video`、`audio`、`embedding`、`rerank`、`vision`、`other` |
| `log_id` | `string` | 無 | 依單筆日誌 `log_id` 精確檢索 |
| `task_id` | `string` | 無 | 依非同步任務 `task_id` 精確檢索 |
| `start_date` | `string` | 無 | 起始時間（站點營運時區 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `end_date` | `string` | 無 | 結束時間（站點營運時區 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `has_video` | `integer` | 全部 | 依是否包含影片輸入篩選（`1` 是，`0` 否） |

* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/logs?page=1&per_page=20&kid=086421" \
  -H "Authorization: Bearer <your_account_key>"
```

* **回應範例**：

```json
{
  "data": [
    {
      "log_id": "log_01jdxyz1234567890abcdef",
      "token_kid": "086421",
      "token_name": "production-app",
      "model": "gpt-4o",
      "endpoint": "/v1/chat/completions",
      "action_type": "聊天",
      "prompt_tokens": 320,
      "completion_tokens": 512,
      "cached_tokens": 0,
      "cost": 0.0098,
      "pre_deduct_gift": 0.0,
      "latency_ms": 920,
      "status_code": 200,
      "is_stream": 1,
      "is_completed": 1,
      "has_video": 0,
      "created_at": "2026-11-29 21:30:15 (UTC+8)"
    }
  ],
  "total": 1,
  "page": 1,
  "per_page": 20,
  "total_cost": 0.0098,
  "total_system_cost": 0.0098,
  "total_gift_cost": 0.0,
  "success_count": 1,
  "fail_count": 0,
  "total_tokens": 832,
  "total_prompt_tokens": 320,
  "total_completion_tokens": 512
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `data` | `array` | 目前頁的呼叫日誌紀錄清單 |
| `data[].log_id` | `string` | 單筆呼叫日誌唯一識別碼 |
| `data[].token_kid` / `data[].token_name` | `string` | 發起請求的權杖編號與名稱 |
| `data[].model` / `data[].endpoint` | `string` | 呼叫的模型 ID 與請求路徑 |
| `data[].action_type` | `string` | 業務類型（如 `聊天`、`圖片`、`影片`、`音訊`） |
| `data[].prompt_tokens` / `data[].completion_tokens` / `data[].cached_tokens` | `integer` | 輸入、輸出與快取命中 Token 數 |
| `data[].cost` / `data[].pre_deduct_gift` | `number` | 本次請求結算總費用與贈送金扣除金額 |
| `data[].latency_ms` | `integer` | 請求耗時（毫秒） |
| `data[].status_code` | `integer` | HTTP 狀態碼（處理中時為 `0`） |
| `data[].is_stream` / `data[].is_completed` / `data[].has_video` | `integer` | 是否串流、是否完成、是否含影片輸入（`1` 是，`0` 否） |
| `data[].created_at` | `string` | 請求建立時間（依站點營運時區格式化） |
| `total` / `page` / `per_page` | `integer` | 符合條件總筆數、目前頁碼與每頁筆數 |
| `total_cost` / `total_system_cost` / `total_gift_cost` | `number` | 總費用、現金錢包消耗與贈送金消耗彙總（僅 `page=1` 回傳） |
| `success_count` / `fail_count` | `integer` | 成功與失敗請求次數彙總（僅 `page=1` 回傳） |
| `total_tokens` / `total_prompt_tokens` / `total_completion_tokens` | `integer` | 總計、輸入與輸出 Token 彙總（僅 `page=1` 回傳） |

---

### 2. 查詢全帳戶非同步任務紀錄

分頁查詢個人帳戶名下全部或指定 `kid` 權杖發起的影片/影像非同步生成任務及已完成產物預覽網址。

* **路徑**：`GET /api/open/v1/task_logs`
* **查詢參數 (Query)**：

| 參數名 | 類型 | 預設值 | 說明 |
| :--- | :--- | :--- | :--- |
| `page` | `integer` | `1` | 頁碼（從 `1` 開始） |
| `per_page` | `integer` | `20` | 每頁筆數（範圍 `1..100`） |
| `kid` | `string` | 全部 | 依權杖唯一編號 `kid` 篩選（相容別名 `token_kid`） |
| `model` | `string` | 全部 | 依模型 ID 關鍵字模糊篩選 |
| `status` | `string` | 全部 | 依狀態篩選：`success`、`fail`、`processing` |
| `action_type` | `string` | 全部 | 依任務類型篩選（如 `image`、`video`、`audio`） |
| `log_id` | `string` | 無 | 依日誌唯一識別碼 `log_id` 精確檢索 |
| `task_id` | `string` | 無 | 依非同步任務 `task_id` 精確檢索 |
| `start_date` | `string` | 無 | 起始時間（站點營運時區 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `end_date` | `string` | 無 | 結束時間（站點營運時區 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |

* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/task_logs?page=1&per_page=20" \
  -H "Authorization: Bearer <your_account_key>"
```

* **回應範例**：

```json
{
  "data": [
    {
      "log_id": "log_01jdvideo9876543210abcd",
      "task_id": "cgt-20261129210000-xxxxx",
      "token_kid": "086421",
      "token_name": "production-app",
      "model": "doubao-seedance-1-0-pro-250528",
      "endpoint": "/v1/video/generations",
      "action_type": "影片",
      "prompt_tokens": 0,
      "completion_tokens": 108000,
      "cached_tokens": 0,
      "cost": 1.5,
      "latency_ms": 42000,
      "status_code": 200,
      "is_completed": 1,
      "has_video": 0,
      "preview_urls": [
        "https://example-cdn.com/videos/output.mp4"
      ],
      "created_at": "2026-11-29 21:10:00 (UTC+8)"
    }
  ],
  "total": 1,
  "page": 1,
  "per_page": 20
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `data` | `array` | 目前頁的非同步任務紀錄清單 |
| `data[].log_id` / `data[].task_id` | `string` | 日誌唯一識別碼與非同步任務唯一 ID |
| `data[].token_kid` / `data[].token_name` | `string` | 發起任務的權杖編號與名稱 |
| `data[].model` / `data[].endpoint` | `string` | 模型 ID 與提交路徑 |
| `data[].action_type` | `string` | 任務類型（如 `影片`、`圖片`） |
| `data[].prompt_tokens` / `data[].completion_tokens` / `data[].cached_tokens` | `integer` | 輸入、輸出與快取命中 Token 數 |
| `data[].cost` / `data[].latency_ms` | `number` / `integer` | 任務結算費用與耗時（毫秒） |
| `data[].status_code` / `data[].is_completed` | `integer` | 終態 HTTP 狀態碼與完成狀態（`1` 已完成，`0` 處理中） |
| `data[].preview_urls` | `string[]` | 任務完成後的生成產物預覽連結清單 |
| `data[].created_at` | `string` | 任務提交時間（依站點營運時區格式化） |
| `total` / `page` / `per_page` | `integer` | 總筆數、目前頁碼與每頁筆數 |
