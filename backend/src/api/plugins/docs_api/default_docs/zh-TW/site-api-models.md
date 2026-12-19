# 模型清單查詢（基礎介面API）

使用 **API 呼叫權杖（`sk-xxx`）** 動態取得目前權杖可用的模型清單或單模型詳情（依目前權杖的模型白名單與帳戶可見範圍自動篩選）。同時相容 **OpenAI 標準協定**、**Anthropic Messages SDK** 與 **Google Gemini 原生協定**。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **驗證請求標頭**：OpenAI 協定使用 `Authorization: Bearer sk-your_api_token`；Anthropic 協定相容 `x-api-key`；Gemini 協定相容 `x-goog-api-key` 或查詢參數 `?key=sk-your_api_token`
> - **單模型查詢**：若模型不存在或不在目前權杖可用範圍內，統一回傳 HTTP `404`

---

### 1. OpenAI / Anthropic 協定模型清單與詳情

適用於 OpenAI SDK、Anthropic SDK、Claude Code、火山方舟等用戶端。當請求攜帶 `anthropic-version` 請求標頭或存取 `/anthropic/v1/models` 時，回應會自動附帶 Anthropic 標準欄位（`type`、`display_name`、`created_at`、`has_more`、`first_id`、`last_id`），同時維持 OpenAI `object` / `data[].id` 相容。

* **清單查詢路徑**：`GET /v1/models`（相容 `/api/v3/models`、`/anthropic/v1/models`、`/api/compatible/v1/models`）
* **單模型詳情路徑**：`GET /v1/models/{model_id}`（相容 `/api/v3/models/{model_id}`、`/anthropic/v1/models/{model_id}`、`/api/compatible/v1/models/{model_id}`）
* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/models" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **回應範例**：

```json
{
  "object": "list",
  "data": [
    {
      "id": "gpt-4o",
      "object": "model",
      "created": 1719441600,
      "owned_by": "OpenAI"
    },
    {
      "id": "gemini-2.5-flash",
      "object": "model",
      "created": 1719441600,
      "owned_by": "Google"
    }
  ]
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `object` | `string` | 固定為 `"list"` |
| `data` | `array` | 目前權杖可用的模型物件清單 |
| `data[].id` | `string` | 呼叫模型時傳入的模型 ID（如 `gpt-4o`） |
| `data[].object` | `string` | 固定為 `"model"` |
| `data[].created` | `integer` | 模型建立時間戳記（Unix 秒） |
| `data[].owned_by` | `string` | 模型所屬供應商名稱（如 `OpenAI`、`Google`） |

---

### 2. Google Gemini 原生協定模型清單與詳情

適用於 Google GenAI SDK 等原生 Gemini 用戶端，讀取 `models` 陣列中的 `name`（去除 `models/` 前綴）或 `baseModelId` 即可取得可呼叫的模型 ID。

* **清單查詢路徑**：`GET /v1beta/models`（攜帶 `x-goog-api-key` 請求 `/v1/models` 時同樣回傳 Gemini 格式）
* **單模型詳情路徑**：`GET /v1beta/models/{model_id}`
* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1beta/models" \
  -H "x-goog-api-key: sk-your_api_token" \
  -H "Content-Type: application/json"
```

* **回應範例**：

```json
{
  "models": [
    {
      "name": "models/gemini-2.5-flash",
      "baseModelId": "gemini-2.5-flash",
      "displayName": "Gemini 2.5 Flash",
      "description": "Google Gemini 2.5 Flash 多模態模型",
      "supportedGenerationMethods": [
        "generateContent",
        "streamGenerateContent"
      ]
    }
  ]
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `models` | `array` | 目前權杖可用的 Gemini 格式模型清單 |
| `models[].name` | `string` | 附 `models/` 前綴的完整資源名稱（如 `models/gemini-2.5-flash`） |
| `models[].baseModelId` | `string` | 實際呼叫時傳入的基礎模型 ID |
| `models[].displayName` | `string` | 模型顯示名稱 |
| `models[].description` | `string` | 模型簡介 |
| `models[].supportedGenerationMethods` | `string[]` | 該模型支援的生成方法清單（如 `generateContent`、`streamGenerateContent`） |
