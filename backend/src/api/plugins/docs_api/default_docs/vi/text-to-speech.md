# API Chuyển văn bản thành giọng nói (Text-to-Speech)

Điểm cuối chuyển văn bản thành giọng nói tương thích chuẩn OpenAI: `POST /v1/audio/speech`.

### 1. Điểm cuối tổng hợp giọng nói
* **Đường dẫn**: `/v1/audio/speech`
* **Phương thức**: `POST`
* **Xác thực**: `Authorization: Bearer sk-your_token`

#### Tham số yêu cầu
| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Có | Tên mô hình TTS, ví dụ `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (cũng tương thích với ID mô hình âm thanh của các hãng đã tích hợp trên nền tảng) |
| `input` | `string` | Có | Nội dung văn bản cần chuyển thành giọng nói; độ dài tối đa tùy theo quy chuẩn từng mô hình |
| `voice` | `string` | Có | Mã giọng đọc: giọng OpenAI chuẩn (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) hoặc ID giọng của hãng tương ứng |
| `response_format` | `string` | Không | Định dạng âm thanh đầu ra: `mp3` (mặc định), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Không | Tốc độ đọc (dải chuẩn OpenAI `0.25`–`4.0`, mặc định `1.0`) |
| `instructions` | `string` | Không | Tùy chọn, chỉ dẫn phong cách/cảm xúc bằng ngôn ngữ tự nhiên (cho các mô hình hỗ trợ như `gpt-4o-mini-tts`) |

#### Ví dụ gọi API
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Xin chào, chào mừng bạn đến với dịch vụ chuyển văn bản thành giọng nói hợp nhất.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Điểm cuối này trả về trực tiếp luồng âm thanh nhị phân thô (`Content-Type` là `audio/mpeg` hoặc MIME tương ứng) và có thể lưu thẳng thành tệp âm thanh để phát.

> [!TIP]
> Ví dụ và tham số các mô hình âm thanh Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) xem tại **[Âm thanh & TTS Doubao]({{doc:volc-audio}})**.
> Ví dụ và tham số các mô hình âm thanh Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) xem tại **[Âm thanh & TTS Qwen]({{doc:qwen-audio}})**.
