# Tạo video HappyWan

Các mô hình video toàn năng của Alibaba Bailian `happywan` (tiêu chuẩn) và `happywan-prime` (tốc độ cao) hỗ trợ `480P`–`1080P`, tối đa `45s` kèm âm thanh, từ văn bản, khung đầu/cuối, tham chiếu đa phương thức, chỉnh sửa và kéo dài. Tài liệu: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **Tương thích OpenAI (khuyên dùng)**: Gửi `POST /v1/video/generations`; kiểm tra `GET /v1/video/generations/{task_id}` (hoặc `/v1/tasks/{task_id}`)
- **Chuyển tiếp gốc Bailian**: Gửi `POST /api/v1/services/aigc/video-generation/video-synthesis` (kèm `X-DashScope-Async: enable`); kiểm tra `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Mặc định & giới hạn**: `1080P`, `duration: -1` (tự động hoặc `2`–`45`), `ratio: "adaptive"`, `audio: true` (đồng giá có/không có âm thanh), `output_format: "mp4"`; giới hạn: ảnh ≤ 50, video ≤ 10, âm thanh ≤ 10.
> - **Loại trừ & ảnh đơn**: Không trộn `first_frame` / `last_frame` với `reference_*`. Khi có video/âm thanh hoặc `reference_task_type` (`reference` / `edit` / `extend`), 1 ảnh đơn tự động thành `reference_image`.

---

## 1. Tích hợp tương thích OpenAI (POST)

### A. Văn bản thành video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Chú mèo con chạy trên mái nhà dưới ánh trăng với đèn neon thành phố phía xa, góc máy điện ảnh",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Khung đầu/cuối (trả về khung cuối)
> 1 URL = `first_frame`, 2+ URL = `reference_image`; truyền rõ `role` cho khung đầu/cuối.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Máy quay tiến mượt mà từ cánh đồng hoa sáng sớm tới hoàng hôn vàng trên biển mây",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Tham chiếu đa phương thức (Ảnh + Video + Âm thanh)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Chuyển động video 1 với nhân vật ảnh 1 và bối cảnh ảnh 2, khớp nhịp âm thanh 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Chỉnh sửa & Kéo dài video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Biến video 1 thành hoạt hình đất sét stop-motion, giữ nguyên chuyển động và âm thanh gốc",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Kéo dài**: đổi `reference_task_type` thành `"extend"`, giữ `ratio: "adaptive"` và chỉ truyền `videos`.

---

## 2. Truy vấn kết quả (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Từ điển tham số

| Tham số | Kiểu | Bắt buộc | Mặc định | Mô tả |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Có** | - | `happywan` (tiêu chuẩn) hoặc `happywan-prime` (tốc độ cao) |
| `prompt` | `string` | Không | - | Mô tả văn bản (bắt buộc nếu thiếu `media`) |
| `images` / `image_urls` | `array` | Không | - | URL hoặc `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Không | - | URL video / âm thanh tham chiếu (≤ 10 mỗi loại; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Không | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, chỉ `videos`) |
| `resolution` / `size` | `string` | Không | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Không | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Không | `-1` | `-1` (tự động) hoặc số nguyên `2`–`45` giây |
| `audio` / `generate_audio` | `boolean` | Không | `true` | `true` tạo rãnh âm thanh / `false` tắt tiếng (đồng giá) |
| `output_format` | `string` | Không | `"mp4"` | `mp4` hoặc `mov` |
| `return_last_frame` | `boolean` | Không | `false` | `true` trả về URL JPEG khung cuối / `false` không trả về |
| `watermark` / `seed` | `bool/int` | Không | `false/-` | `watermark`: `true` thêm / `false` không thêm; `seed`: số nguyên seed ngẫu nhiên |

---

## 4. Chuyển tiếp gốc Bailian (Di chuyển SDK)

Người dùng DashScope SDK **chỉ cần đổi Base URL thành `https://{{domain}}`** kèm token của bạn (kiểm tra qua `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Cảnh nhảy đường phố kết hợp nhân vật ảnh 1 và chuyển động video 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Ví dụ phản hồi

**Gửi tác vụ**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Hoàn tất**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

Ngay cả khi HTTP 200 trong quá trình truy vấn bất đồng bộ vẫn có thể xuất hiện `"status": "failed"`, xem chi tiết tại [Mã lỗi thường gặp của Gateway & Khắc phục sự cố]({{error_codes_href}}).
