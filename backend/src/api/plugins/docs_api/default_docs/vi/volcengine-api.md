# Hướng dẫn API gốc Volcengine Ark

Nếu client của bạn đã sử dụng đường dẫn yêu cầu của Volcengine Ark, chỉ cần trỏ Base URL sang nền tảng này và dùng API Key của nền tảng, không cần viết lại sang định dạng OpenAI.

### 1. Trò chuyện & Phản hồi gốc (Chat & Responses)
* **Endpoint trò chuyện**: `/api/v3/chat/completions`
* **Endpoint phản hồi gốc**: `/api/v3/responses`
* **Phương thức yêu cầu**: `POST`

Hỗ trợ Request Payload của Volcengine Ark. Xem quy cách tham số tại [Tài liệu chính thức Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API Chat & Responses](https://www.volcengine.com/docs/82379/1298454)

### 2. Giao diện Tạo ảnh gốc (Image Generations)
* **Endpoint**: `/api/v3/images/generations`
* **Phương thức yêu cầu**: `POST`

Khuyên dùng bản tốc độ cao `doubao-seedream-5-0-flash-260915` hoặc bản tinh xảo `doubao-seedream-5-0-pro-260628` (cả hai đều hỗ trợ ảnh đơn độ nét cao, tách lớp `layer_decomposition`, kênh trong suốt `background`). **Lưu ý: Cả Flash và Pro đều chỉ hỗ trợ ảnh đơn, không hỗ trợ tạo bộ ảnh và `sequential_image_generation` (nghiêm cấm cấu hình, nếu không sẽ báo lỗi)**; nhu cầu tạo bộ ảnh vui lòng dùng `doubao-seedream-5-0-260128`. Xem request body theo từng kịch bản tại mục "Tạo ảnh doubao-seedream". [API Tạo ảnh](https://www.volcengine.com/docs/82379/1541523)

### 3. Tác vụ Tạo video gốc (Video Studio)
* **Gửi tác vụ**: `/api/v3/contents/generations/tasks` (`POST`)
* **Truy vấn trạng thái tác vụ**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Hủy/Xóa tác vụ**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Liệt kê lịch sử tác vụ**: `/api/v3/contents/generations/tasks` (`GET`)

Khuyên dùng `doubao-seedance-2-5`. Giá trị `role` của `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API Tạo Video](https://www.volcengine.com/docs/82379/1520757)

2.5: thời lượng `4`–`30` hoặc `-1`; đa phương thức dùng `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` là `mp4`/`mov`. Chỉnh sửa bắt buộc `ratio=adaptive` và `duration=-1`; khung đầu/kéo dài bắt buộc `ratio=adaptive`. Xem body theo từng kịch bản tại mục "Tạo video Seedance". Các mô hình cũ như 2.0 xem ở cuối bài viết đó.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "Nhân vật trong ảnh tham chiếu bước đi trên con phố sau mưa"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Tổng hợp giọng nói & Tạo âm thanh (TTS & Audio)
* **Tạo âm thanh 1.5 (đồng bộ)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); văn bản, tham chiếu âm thanh/ảnh/video, tách track (`separate_audio`), lồng tiếng 30 ngôn ngữ (`dubbing_video`); tính phí/phút theo `usage.duration_ms` 4 mức (lỗi 0 phí).
* **TTS 3.0 (luồng JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); chọn giọng 3.0 trong đường dẫn, hỗ trợ `instructions` & timestamp; tính theo ký tự (Hán=2, khác=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — xác thực `X-Api-Key`, chọn mô hình qua `X-Api-Resource-Id` hoặc `model`; trả khung JSON Base64.
* **Tạo âm thanh 1.0 (đồng bộ)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); phải dẫn chiếu `references` theo thứ tự `@音频1`–`@音频3`, ảnh không dùng chung với giọng/âm thanh; tính theo giây `original_duration`.

> [!TIP]
> Lấy âm thanh nhị phân trực tiếp dùng `/v1/audio/speech`; ví dụ `curl`, bảng tham số và quy tắc `@音频N` xem tại **[Âm thanh & TTS Doubao]({{doc:volc-audio}})**.

### 5. Giao diện Nhúng Đa phương thức (Multimodal Embeddings)
* **Endpoint**: `/api/v3/embeddings/multimodal` (`POST`)

Tương thích Request Payload gốc của Volcengine Ark, hỗ trợ trích xuất vector đặc trưng đa phương thức ảnh-văn bản; gateway tính phí độc lập với độ chính xác cao theo phân bố token đa phương thức (token văn bản và token ảnh).

### 6. Tác vụ Tạo 3D gốc (3D Generation)
* **Gửi / Truy vấn / Hủy**: Endpoint gốc `/api/v3/contents/generations/tasks` (`POST`) và `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) tự động phân luồng theo loại mô hình; đường dẫn tương thích OpenAI là `/v1/3d/generations` và `/v1/3d/generations/{task_id}`.
* **Mô hình hỗ trợ**: `doubao-seed3d-2-0-260328` (Một ảnh sang 3D), `hyper3d-gen2-260112` (Văn bản / Ảnh sang 3D), `hitem3d-2-0-251223` (Ảnh / Đa góc nhìn sang 3D).
* **Tham số chính**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; tệp kết quả trả về trong `content.file_url` và tính phí theo `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Xem đặc tả OpenAI tại **[Tạo mô hình 3D]({{doc:3d}})**; xem ví dụ Seed3D / Hyper3D / Hitem3D và từ điển tham số đầy đủ tại **[Tạo 3D Volcengine]({{doc:volc-3d}})**.
