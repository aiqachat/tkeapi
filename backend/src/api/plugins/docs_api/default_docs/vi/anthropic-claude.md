# Hướng dẫn API Gốc Anthropic Claude

Đường dẫn tương thích Anthropic Messages. Có thể gửi trực tiếp payload yêu cầu Claude (ví dụ: `claude-3-5-sonnet-20241022`). [Tài liệu chính thức Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Tạo hội thoại tin nhắn (Messages API)
* **Đường dẫn yêu cầu**: `/v1/messages`
* **Phương thức yêu cầu**: `POST`

#### Giải thích các tham số yêu cầu cốt lõi
* **model** (string, bắt buộc)
  Chỉ định tên mô hình Claude, ví dụ: `claude-3-5-sonnet-20241022`.
* **messages** (array, bắt buộc)
  Mảng dữ liệu lịch sử hội thoại, có cấu trúc như `[{"role": "user", "content": "Xin chào"}]`.
* **max_tokens** (integer, bắt buộc)
  Giới hạn số lượng Token tối đa được tạo ra. Lưu ý: Giao thức chính thức của Anthropic yêu cầu bắt buộc phải điền tham số này.
* **system** (string, tùy chọn)
  Từ gợi ý hệ thống (System Prompt), được sử dụng để thiết lập vai trò và hành vi của mô hình.
* **stream** (boolean, tùy chọn)
  `true` trả về từng chữ theo luồng (SSE) / `false` trả về toàn bộ một lần (mặc định `false`).
* **temperature** (number, tùy chọn)
  Nhiệt độ lấy mẫu (temperature), nằm trong khoảng từ `0.0` đến `1.0`.

#### Ví dụ gọi API (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Xin chào, hãy mô tả các đặc điểm cốt lõi của bạn trong một câu."}
    ]
  }'
```

### 2. Phương thức xác thực API
Khi gọi API Claude gốc, gateway hỗ trợ hai loại header xác thực sau:
1. **Xác thực Bearer Token thống nhất (Khuyến nghị)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **API Key chính thức của Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```