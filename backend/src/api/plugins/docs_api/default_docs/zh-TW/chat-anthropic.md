# 對話訊息 (Anthropic)

Anthropic 相容路徑：`POST /v1/messages`，適合已串接 Anthropic SDK 或原生協定的業務。[Messages API](https://docs.anthropic.com/en/api/messages)

* **路徑**: `https://{{domain}}/v1/messages`
* **驗證**: `x-api-key: sk-your_token_here`
* **必填 Header**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: 必填

多模態時 `content` 為陣列；圖片使用 `type: image`，**僅支援 base64**（`source.type = base64`），不支援 URL。

---

## 1. 純文字

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "你好，請用一句話介紹你自己。"}
    ]
  }'
```

---

## 2. 多模態：圖片 + 文字（Base64）

`data` 為**純 base64**（請勿帶有 `data:image/...;base64,` 前綴）。

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "這張圖裡有什麼？簡要說明。" }
        ]
      }
    ]
  }'
```

`media_type`：`image/jpeg`、`image/png`、`image/gif`、`image/webp`。

---

## 3. 多模態：多圖對比

繼續追加多個 base64 `image`，最後接續 `text`：

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "對比這兩張圖的差異。" }
        ]
      }
    ]
  }'
```

---

## 4. 常用參數

| 參數 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | string | 是 | Claude 模型 ID |
| `messages` | array | 是 | `content`：字串，或 `[text / image(base64)]` |
| `max_tokens` | integer | 是 | 最大生成長度 |
| `stream` | boolean | 否 | `true` 串流回傳（SSE） / `false` 一次性回傳（預設 `false`） |
| `temperature` | number | 否 | 0~1 |
| `system` | string | 否 | 系統提示（頂層欄位，不在 messages 內） |

SDK：官方 `anthropic`，`base_url="https://{{domain}}"`（會自動拼接 `/v1`），`api_key` 填寫本平台 Token。

> OpenAI 相容聊天（`/v1/chat/completions`）請見選單「聊天 Chat」。
