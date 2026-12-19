# Giao diện Trò chuyện và Phản hồi

Giao diện trò chuyện tương thích OpenAI. Tích hợp theo các ví dụ bên dưới với Khóa API nền tảng của bạn.

### 1. Giao diện Đối thoại Trò chuyện (Chat Completions)
* **Đường dẫn**: `/v1/chat/completions`
* **Phương thức yêu cầu**: `POST`

#### Giải thích các tham số yêu cầu cốt lõi
| Tên tham số | Kiểu dữ liệu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Có | Tên mô hình mục tiêu, ví dụ `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Có | Mảng tin nhắn lịch sử hội thoại, ví dụ `[{"role": "user", "content": "Xin chào"}]` |
| `stream` | `boolean` | Không | `true` trả về từng chữ theo luồng (SSE) / `false` trả về toàn bộ một lần (mặc định `false`) |
| `temperature` | `number` | Không | Nhiệt độ lấy mẫu (0~2), giá trị càng cao tính ngẫu nhiên càng mạnh, khuyến nghị từ `0.7` đến `1.0` |
| `max_tokens` | `integer` | Không | Giới hạn số lượng Token tối đa được tạo ra bởi mô hình |
| `tools` | `array` | Không | Danh sách các công cụ (Function Calling) mà mô hình có thể gọi |

#### Ví dụ gọi từ Terminal (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Hãy giải thích rối lượng tử là gì."}
    ],
    "stream": false
  }'
```

### 2. Giao diện Responses
* **Đường dẫn**: `/v1/responses`
* **Phương thức yêu cầu**: `POST`

> [!NOTE]
> Dùng `/v1/responses` khi client đã dùng định dạng Responses. Vẫn áp dụng tính phí, hạn ngạch và nhật ký.

#### Ví dụ yêu cầu
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Nội dung yêu cầu truyền thẳng"}
  ],
  "stream": false
} 
```