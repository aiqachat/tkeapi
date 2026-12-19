# Google Gemini 原生介面說明

若使用 Google SDK 或 Gemini 請求格式，依下方路徑並以本平台 API 金鑰呼叫即可。[Gemini API 官方文件](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. 文字生成 (Non-stream)
* **官方原生路徑**: `/v1/models/{model}:generateContent` (相容 `/v1beta/models/{model}:generateContent`)
* **請求方式**: `POST`

### 2. 串流生成 (Streaming)
* **官方原生路徑**: `/v1/models/{model}:streamGenerateContent` (相容 `/v1beta/models/{model}:streamGenerateContent`)
* **請求方式**: `POST`

#### 核心請求酬載範例
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "請扮演我的私人旅遊助手，規劃一份 3 天的京都賞櫻路線。"
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "你是一位專業的旅遊規劃師，語氣親切幽默。"
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Interactions 統一互動介面 (v1 / v1beta)
* **官方原生路徑**: `/v1/interactions` (相容 `/v1beta/interactions`)
* **請求方式**: `POST`

Google Gemini 全新統一互動介面，支援直接指定 `model`（或 `agent`）與 `input`（文字、多模態或多輪互動），並支援 `system_instruction`、`tools`、`response_format` 等原生參數。

#### 核心請求酬載範例
```json
{
  "model": "gemini-2.5-flash",
  "input": "請幫我制定一份 3 天的京都賞櫻路線。",
  "system_instruction": "你是一位專業的旅遊規劃師，語氣親切幽默。",
  "stream": false
}
```

#### 驗證方式（三選一）
* 標準標頭: `Authorization: Bearer sk-your_token`
* Google 標頭: `X-Goog-Api-Key: sk-your_token`
* URL 尾部參數: `?key=sk-your_token`