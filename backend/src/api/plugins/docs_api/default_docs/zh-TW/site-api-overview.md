# 概述與認證（基礎介面API）

基礎介面API 使用 **API 呼叫權杖（`sk-xxx`）** 驗證，適用於大模型呼叫以及目前權杖自身的配額、日誌與可用模型查詢。您可在主控台 **「權杖管理」** 頁面建立與管理 API 呼叫權杖。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **金鑰取得**：主控台 **「權杖管理」** 頁面建立（以 `sk-` 開頭）
> - **時間格式**：介面回傳的時間欄位統一依 **站點營運時區** 輸出（如 `2026-11-29 21:30:00 (UTC+8)`）

---

### 1. 基礎介面一覽

| 模組 | 介面路徑 | 說明 |
| :--- | :--- | :--- |
| **模型呼叫** | `/v1/*`、`/v1beta/*` 等 | 呼叫聊天、影像、影片、語音、向量等大模型介面（支援 OpenAI、Anthropic、Gemini、火山方舟等協定） |
| **權杖配額與資訊** | `GET /v1/balance` | 查詢目前權杖自身的即時配額、週期消耗與限額設定 |
| **目前權杖日誌** | `GET /v1/logs` | 分頁查詢目前權杖自身產生的大模型呼叫紀錄與費用彙總 |
| **目前權杖非同步任務** | `GET /v1/task_logs` | 分頁查詢目前權杖自身發起的影片/影像非同步任務紀錄與產物預覽網址 |
| **可用模型清單** | `GET /v1/models`、`GET /v1beta/models`、`GET /anthropic/v1/models` | 動態查詢目前權杖可用的模型清單與單模型詳情 |

---

### 2. 驗證方式

所有基礎介面均直接使用 **API 呼叫權杖（`sk-xxx`）** 驗證，相容以下請求標頭或查詢參數，可直接設定至業務服務或第三方用戶端（如 Claude Code、Codex、Cursor、Cline、Cherry Studio 等）：

| 驗證方式 | 範例 | 適用場景 |
| :--- | :--- | :--- |
| **Bearer 請求標頭（推薦）** | `Authorization: Bearer sk-your_api_token` | 通用 REST / OpenAI SDK（scheme 不分大小寫，同時相容 `Token <key>`） |
| **Anthropic / 相容請求標頭** | `x-api-key: sk-your_api_token` | Anthropic SDK / Claude Code / 火山方舟 |
| **Google 請求標頭 / 查詢參數** | `x-goog-api-key: sk-your_api_token` 或 `?key=sk-your_api_token` | Google GenAI SDK / Gemini |

* **請求標頭範例**：

```http
Authorization: Bearer sk-your_api_token
```

---

### 3. 常見狀態碼說明

| HTTP 狀態碼 | 常見原因 |
| :--- | :--- |
| `401 Unauthorized` | 缺少驗證標頭、格式錯誤或權杖不存在 |
| `402 Payment Required` | 帳戶可用餘額不足 |
| `403 Forbidden` | 權杖已停用、已過期、額度/次數耗盡、模型或來源 IP 不在白名單 |
| `404 Not Found` | 請求的模型不存在或不在目前權杖可用範圍內 |
| `429 Too Many Requests` | 觸發權杖 RPS / RPM 限頻或查詢頻率限制 |
