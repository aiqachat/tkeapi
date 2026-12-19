# Google Gemini 原生接口说明

若使用 Google SDK 或 Gemini 请求格式，按下方路径并以本平台 API 密钥调用即可。[Gemini API 官方文档](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. 文本生成 (Non-stream)
* **官方原生路径**: `/v1/models/{model}:generateContent` (兼容 `/v1beta/models/{model}:generateContent`)
* **请求方式**: `POST`

### 2. 流式生成 (Streaming)
* **官方原生路径**: `/v1/models/{model}:streamGenerateContent` (兼容 `/v1beta/models/{model}:streamGenerateContent`)
* **请求方式**: `POST`

#### 核心请求载荷示例
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "请扮演我的私人旅行助手，规划一份 3 天的京都赏樱路线。"
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "你是一个专业的旅行规划师，语气亲切幽默。"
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

### 3. Interactions 统一交互接口 (v1 / v1beta)
* **官方原生路径**: `/v1/interactions` (兼容 `/v1beta/interactions`)
* **请求方式**: `POST`

Google Gemini 全新统一交互接口，支持直接指定 `model`（或 `agent`）与 `input`（文本、多模态或多轮交互），并支持 `system_instruction`、`tools`、`response_format` 等原生参数。

#### 核心请求载荷示例
```json
{
  "model": "gemini-2.5-flash",
  "input": "请帮我制定一份 3 天的京都赏樱路线。",
  "system_instruction": "你是一个专业的旅行规划师，语气亲切幽默。",
  "stream": false
}
```

#### 鉴权方式（三选一）
* 标准头: `Authorization: Bearer sk-your_token`
* Google 头: `X-Goog-Api-Key: sk-your_token`
* URL 尾部参数: `?key=sk-your_token`