# Giao thức MAGI-2 Native & Tương thích Ark

Trỏ Base URL của Sand.ai hoặc Ark SDK về nền tảng này và thay API key để gọi trực tiếp. [Tài liệu Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Điểm cuối chính thức
* **Gửi tác vụ gốc Sand.ai**: `POST /v2/generations`
* **Truy vấn kết quả gốc Sand.ai**: `GET /v2/generations/{id}`
* **Gửi tác vụ tương thích Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Truy vấn kết quả tương thích Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Header xác thực**: `Authorization: Bearer sk-your_token_here`

### 2. Trạng thái & Ràng buộc
* **Native (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Ràng buộc**: Cố định `1080p` (theo diện tích điểm ảnh tương đương ≈ `1920×1080`), `4`–`30`s hoặc `-1` tự động, hỗ trợ tỷ lệ `adaptive`, bật âm thanh mặc định, trả nguyên văn `safetyIdentifier` / `safety_identifier` khi tra cứu, chỉ nhận URL `https://` công khai, không gửi `watermark`.

### 3. Ví dụ

#### A. Tham chiếu đa phương thức gốc Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Vũ công áo lụa đỏ múa trong con hẻm đá rực ánh đèn lồng cùng tiếng đàn cổ cầm" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Khung hình đầu-cuối tương thích Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "Sương sớm tan dần khi máy quay lướt mượt tới mặt hồ núi rực nắng" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Với Ark SDK, đặt `base_url` thành `https://{{domain}}/compatible/ark/api/v3`; tra cứu qua `GET /v2/generations/{id}` hoặc `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Xem bảng tham số đầy đủ tại **[Tạo video MAGI-2]({{doc:magi-video}})**.
