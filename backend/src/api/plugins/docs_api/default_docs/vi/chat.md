# Hoàn thiện Hội thoại (Chat)

Tương thích OpenAI: `POST /v1/chat/completions`. Tích hợp thống nhất các mô hình ngôn ngữ lớn phổ biến.

* **Đường dẫn**: `https://{{domain}}/v1/chat/completions`
* **Xác thực**: `Authorization: Bearer sk-your_token_here`

Khi dùng đa phương thức, đổi `content` từ chuỗi thành mảng; xem `type` của từng phần ở các ví dụ bên dưới. Việc có hỗ trợ ảnh/âm thanh/video hay không tùy thuộc vào mô hình được chọn.

---

## 1. Chỉ văn bản

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Xin chào, hãy giới thiệu về bản thân bạn trong một câu."}
    ],
    "stream": false
  }'
```

---

## 2. Đa phương thức: Hình ảnh + Văn bản

`type: image_url`, `url` hỗ trợ HTTP(S) hoặc `data:image/...;base64,...`.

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
          { "type": "text", "text": "Trong bức ảnh này có gì? Mô tả ngắn gọn." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Khi có nhiều ảnh, tiếp tục thêm các phần `image_url`.

---

## 3. Đa phương thức: Âm thanh + Văn bản

Hai cách viết phổ biến (chọn theo năng lực của mô hình):

**A. Kiểu OpenAI `input_audio` (base64)**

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
          { "type": "text", "text": "Đoạn âm thanh này đang nói gì? Tóm tắt bằng tiếng Việt." },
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

**B. Kiểu URL `audio_url` (một số kênh hỗ trợ)**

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
          { "type": "text", "text": "Hãy chép lời và tóm tắt đoạn âm thanh này." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Chuyển văn bản thành giọng nói (TTS) vui lòng dùng API riêng `POST /v1/audio/speech`, không thuộc đa phương thức `messages` trò chuyện.

---

## 4. Đa phương thức: Video + Văn bản (một số mô hình)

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
          { "type": "text", "text": "Tóm tắt nội dung chính của video này." },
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

## 5. Tham số thường dùng

| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | string | Có | ID mô hình |
| `messages` | array | Có | `content`: chuỗi hoặc `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Không | `true` trả về theo luồng (SSE) / `false` trả về một lần (mặc định `false`) |
| `temperature` | number | Không | 0~2 |
| `max_tokens` | integer | Không | Độ dài tạo tối đa |

SDK: `openai` chính thức, `base_url="https://{{domain}}/v1"`, `api_key` điền Token của nền tảng này.
