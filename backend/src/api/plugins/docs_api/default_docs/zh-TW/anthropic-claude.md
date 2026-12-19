# Anthropic Claude 原生介面說明

Anthropic Messages 相容路徑。可直接傳送 Claude 請求主體（如 `claude-3-5-sonnet-20241022`）。[Messages API 官方文件](https://docs.anthropic.com/en/api/messages)

### 1. 訊息生成對話 (Messages API)
* **請求路徑**: `/v1/messages`
* **請求方式**: `POST`

#### 核心請求參數說明
* **model** (string, 必填)
  指定 Claude 模型名稱，如 `claude-3-5-sonnet-20241022`。
* **messages** (array, 必填)
  歷史對話資料陣列，結構如 `[{"role": "user", "content": "你好"}]`。
* **max_tokens** (integer, 必填)
  生成的最大 Token 數量限制。注意：Anthropic 官方協定要求此參數必須填寫。
* **system** (string, 選填)
  系統提示詞（System Prompt），用於設定模型的角色與行為。
* **stream** (boolean, 選填)
  `true` 串流逐字回傳（SSE） / `false` 完整一次性回傳（預設 `false`）。
* **temperature** (number, 選填)
  取樣溫度，介於 `0.0` 到 `1.0` 之間。

#### 呼叫範例 (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "你好，請用一句話描述你自己的核心特徵。"}
    ]
  }'
```

### 2. 介面驗證方式
呼叫原生 Claude 介面時，閘道支援以下兩種驗證請求標頭：
1. **統一 Bearer Token 驗證 (推薦)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Anthropic 官方 API Key**:
   ```http
   x-api-key: sk-your_token
   ```