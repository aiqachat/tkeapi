# Hướng dẫn Giao thức Gốc Kling AI

Các đường dẫn giao thức gốc chính thức của Kling. Gọi bằng Khóa API nền tảng của bạn. [API Tạo ảnh](https://klingai.com/document-api/apiReference/model/OmniImage) | [API Tạo video](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Giao diện Mô hình Video (Chính thức Gốc)
* **Tạo video từ văn bản**: `/text-to-video/{model_id}` (`POST`)
* **Tạo video từ ảnh**: `/image-to-video/{model_id}` (`POST`)
* **Tạo video từ tham chiếu Omni**: `/omni-video/{model_id}` (`POST`)
* **Chuyển bản nháp thành video chính**: `/draft-to-video/{model_id}` (`POST`)
* **Truy vấn trạng thái tác vụ**: `/tasks?task_ids={task_id}` (`GET`)

*Lưu ý: Giao diện truy vấn hỗ trợ tra cứu trạng thái một hoặc nhiều tác vụ qua tham số truy vấn URL `task_ids`.*

### 2. Ví dụ gốc Kling 4.5 (`kling-4.5`)
Hỗ trợ văn bản, khung đầu/đầu-cuối và nâng cấp bản nháp (`1080p` bản chính, `480p` bản nháp không cần `draft`, `4`–`45`s, tỷ lệ `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; không ảnh/video/âm thanh tham chiếu). Xem OpenAI tại [Tạo video Kling]({{doc:kling-video}}).

* **Tạo video từ văn bản** (`POST /text-to-video/kling-4.5`; đặt `resolution: "480p"` để tạo nháp):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Tạo video từ ảnh / Khung hình đầu-cuối** (`POST /image-to-video/kling-4.5`; đặt `prompt` trong `contents`, không truyền `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Chuyển nháp thành video chính (`1080p`)** (`POST /draft-to-video/kling-4.5`; `draft_id` lấy từ `/tasks` `data[0].outputs[0].id` hoặc `id` tác vụ):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Truy vấn trạng thái tác vụ** (`GET /tasks?task_ids={task_id}`, trả về định dạng Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Giao diện Mô hình Ảnh
* **Tạo ảnh từ văn bản/ảnh tiêu chuẩn**: `/v1/images/generations` (`POST`)
* **Tạo ảnh từ nhiều ảnh**: `/v1/images/multi-image2image` (`POST`)
* **Tạo ảnh Omni**: `/v1/images/omni-image` (`POST`)
* **Truy vấn trạng thái tác vụ**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Tài liệu Chính thức Tham khảo của Kling
Đối với cấu trúc payload yêu cầu chi tiết (ví dụ: điều khiển góc máy `camera_control`, kiểm soát tỷ lệ `aspect_ratio`, ảnh khung hình đầu cuối, v.v.), vui lòng đối chiếu tiêu chuẩn chính thức. Bạn có thể mở tài liệu chính thức từ đây:
* [Đặc tả Kling 4.5 Tạo video từ văn bản](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Đặc tả Kling 4.5 Tạo video từ ảnh](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Đặc tả Kling 4.5 Chuyển nháp thành video](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Đặc tả Chính thức Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Đặc tả Chính thức Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)