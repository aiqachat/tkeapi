# Chat Completions (Chat)

OpenAI-compatible: `POST /v1/chat/completions`. Unified access to mainstream large language models.

* **Path**: `https://{{domain}}/v1/chat/completions`
* **Auth**: `Authorization: Bearer sk-your_token_here`

For multimodal input, change `content` from a string to an array; see the examples below for each part's `type`. Support for images, audio, or video depends on the selected model.

---

## 1. Text only

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Hello, introduce yourself in one sentence."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal: Image + Text

`type: image_url`, where `url` supports HTTP(S) or `data:image/...;base64,...`.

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
          { "type": "text", "text": "What is in this image? Briefly explain." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

For multiple images, append additional `image_url` parts.

---

## 3. Multimodal: Audio + Text

Two common formats (choose based on model capabilities):

**A. OpenAI-style `input_audio` (base64)**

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
          { "type": "text", "text": "What is this audio saying? Summarize it in English." },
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

**B. URL-style `audio_url` (supported by selected models)**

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
          { "type": "text", "text": "Please transcribe and summarize this audio." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Text-to-Speech (TTS) uses the dedicated endpoint `POST /v1/audio/speech` and is not part of chat `messages` multimodality.

---

## 4. Multimodal: Video + Text (Selected Models)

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
          { "type": "text", "text": "Summarize the main content of this video." },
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

## 5. Common Parameters

| Param | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `model` | string | Yes | Model ID |
| `messages` | array | Yes | `content`: string or `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | No | `true` stream (SSE) / `false` single response (default `false`) |
| `temperature` | number | No | 0~2 |
| `max_tokens` | integer | No | Max output tokens |

SDK: official `openai` with `base_url="https://{{domain}}/v1"` and your platform Token as `api_key`.
