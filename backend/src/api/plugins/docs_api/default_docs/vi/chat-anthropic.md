# Tin nhắn Hội thoại (Anthropic)

Đường dẫn tương thích Anthropic: `POST /v1/messages`, phù hợp cho hệ thống đã tích hợp Anthropic SDK hoặc giao thức gốc. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Đường dẫn**: `https://{{domain}}/v1/messages`
* **Xác thực**: `x-api-key: sk-your_token_here`
* **Header bắt buộc**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: Bắt buộc

Khi truyền đa phương thức, `content` là một mảng; hình ảnh sử dụng `type: image`, **chỉ hỗ trợ base64** (`source.type = base64`), không hỗ trợ URL.

---

## 1. Chỉ văn bản

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Xin chào, hãy giới thiệu về bản thân bạn trong một câu."}
    ]
  }'
```

---

## 2. Đa phương thức: Hình ảnh + Văn bản (Base64)

`data` là **base64 thuần** (không kèm tiền tố `data:image/...;base64,`).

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
          { "type": "text", "text": "Trong bức ảnh này có gì? Mô tả ngắn gọn." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Đa phương thức: So sánh nhiều ảnh

Tiếp tục thêm nhiều phần `image` base64, cuối cùng là phần `text`:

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
          { "type": "text", "text": "So sánh sự khác biệt giữa hai bức ảnh này." }
        ]
      }
    ]
  }'
```

---

## 4. Tham số thường dùng

| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | string | Có | ID mô hình Claude |
| `messages` | array | Có | `content`: chuỗi, hoặc `[text / image(base64)]` |
| `max_tokens` | integer | Có | Độ dài tạo tối đa |
| `stream` | boolean | Không | `true` trả về theo luồng (SSE) / `false` trả về một lần (mặc định `false`) |
| `temperature` | number | Không | 0~1 |
| `system` | string | Không | Lời nhắc hệ thống (trường cấp cao nhất, không nằm trong messages) |

SDK: `anthropic` chính thức, `base_url="https://{{domain}}"` (sẽ tự động nối `/v1`), `api_key` điền Token của nền tảng này.

> Trò chuyện tương thích OpenAI (`/v1/chat/completions`) xem tại mục **Trò chuyện (Chat)**.
