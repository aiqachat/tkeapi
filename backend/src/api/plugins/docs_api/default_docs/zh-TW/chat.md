# 對話補全 (Chat)

OpenAI 相容：`POST /v1/chat/completions`。統一串接主流大型語言模型。

* **路徑**: `https://{{domain}}/v1/chat/completions`
* **驗證**: `Authorization: Bearer sk-your_token_here`

多模態時請將 `content` 從字串改為陣列；各 part 的 `type` 請見下方範例。是否支援圖片/音訊/影片取決於所選模型。

---

## 1. 純文字

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "你好，請用一句話介紹你自己。"}
    ],
    "stream": false
  }'
```

---

## 2. 多模態：圖片 + 文字

`type: image_url`，`url` 支援 HTTP(S) 或 `data:image/...;base64,...`。

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "這張圖裡有什麼？簡要說明。" },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

多圖時請繼續追加多個 `image_url` part。

---

## 3. 多模態：音訊 + 文字

兩種常見寫法（依模型能力選擇）：

**A. OpenAI 風格 `input_audio`（base64）**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "這段音訊在說什麼？用中文總結。" },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. URL 風格 `audio_url`（部分模型支援）**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "請轉錄並總結這段音訊。" },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> 文字轉語音（TTS）請使用獨立介面 `POST /v1/audio/speech`，不屬於聊天 `messages` 多模態。

---

## 4. 多模態：影片 + 文字（部分模型）

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "概括這段影片的主要內容。" },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. 常用參數

| 參數 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | string | 是 | 模型 ID |
| `messages` | array | 是 | `content`：字串或 `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | 否 | `true` 串流回傳（SSE） / `false` 一次性回傳（預設 `false`） |
| `temperature` | number | 否 | 0~2 |
| `max_tokens` | integer | 否 | 最大生成長度 |

SDK：官方 `openai`，`base_url="https://{{domain}}/v1"`，`api_key` 填寫本平台 Token。
