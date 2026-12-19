# Tạo video Kling

Tương thích OpenAI: `POST /v1/video/generations`. Tuyến gốc 4 dòng (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (xem [Hướng dẫn Giao thức Gốc Kling AI]({{doc:kling-ai}})).

* **Gửi tác vụ**: `POST /v1/video/generations` hoặc tuyến gốc `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Truy vấn**: Tuyến tương thích `GET /v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`; tuyến gốc `GET /tasks?task_ids=${task_id}`

---

## 1. Ví dụ mã nguồn gửi tác vụ tạo video (POST)

* **HTTP Method**: `POST`
* **Đường dẫn yêu cầu**: `https://{{domain}}/v1/video/generations`
* **Header xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo video từ văn bản cổ điển
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Đêm mưa dưới ánh đèn neon đô thị sầm uất, một người đi bộ cầm ô bước đi chậm rãi trên mặt đường đọng nước, phong cách điện ảnh chân thực, ánh sáng và bóng đổ loang lổ",
    "negative_prompt": "khung hình mờ, chất lượng thấp, chi thể biến dạng, hình mờ bản quyền (watermark)",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Tạo video từ ảnh cổ điển (Kiểm soát khung hình đầu & cuối)
Truyền 2 URL ảnh: ảnh thứ nhất là khung hình đầu, ảnh thứ hai là khung hình cuối, tạo chuyển tiếp mượt mà giữa hai ảnh.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Chuyển cảnh mượt mà từ nụ cười của nhân vật ở bức ảnh đầu tiên sang biểu cảm ngạc nhiên ở bức ảnh thứ hai, chuyển động chân thực tự nhiên",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Tham chiếu hòa trộn nhiều ảnh (Độc quyền Kling-v3-omni)
`kling-v3-omni` hỗ trợ tham chiếu nhiều ảnh. Có thể dùng dạng đối tượng để chỉ định `role` cho từng ảnh (như `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Tham khảo nữ chính trong ảnh 1 và bối cảnh quán cà phê cổ điển trong ảnh 2, tạo một cảnh quay cần cẩu chuyển động mượt mà",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Tạo đa phương thức kết hợp Tham chiếu ảnh + Tham chiếu video (Độc quyền Kling-v3-omni)
Có thể truyền đồng thời cả ảnh và video làm tham chiếu. Sử dụng `role` (hoặc `type` tương đương) để chỉ định chính xác hơn mục đích của ảnh.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Lấy nhân vật trong ảnh 1 làm nhân vật chính, tái hiện hoàn hảo các động tác Thái Cực Quyền từ video 2, chuyển động mượt mà, phong cách HD chân thực",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Hỗ trợ văn bản, khung đầu/đầu-cuối, nháp `480p` và nâng cấp `1080p` (`4`–`45`s; không hỗ trợ ảnh/video/âm thanh tham chiếu):

* **Văn bản / Khung đầu-cuối (`1080p`; bỏ `images` cho văn bản; 1 ảnh = đầu, 2 ảnh = đầu & cuối)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **Bản nháp `480p` & nâng cấp `1080p`** (`resolution: "480p"` tự động bật `draft: true`, truyền `draft: true` tường minh vẫn tương thích; khi nâng cấp truyền `draft_id` hoặc `draft_task_id` kèm `id` tác vụ hoặc `/tasks` `outputs[0].id`):
```bash
# 1) Tạo bản nháp 480p (chỉ cần resolution: "480p")
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Nâng cấp từ draft_id bản nháp lên 1080p (cũng hỗ trợ draft_task_id)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Truy vấn kết quả tác vụ (GET)

* **Đường dẫn yêu cầu**: `/v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`
* **Ví dụ gọi API**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Từ điển tham số đầy đủ

| Tên tham số tương thích OpenAI | Kiểu | Bắt buộc | Mặc định | Mô tả và giới hạn |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Có** | - | Tên mô hình tạo video, ví dụ `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Có** | - | Mô tả chuyển động khung cảnh, tối đa 2.000 ký tự. |
| `negative_prompt` | `string` | Không | - | Prompt phủ định, dùng để tránh các yếu tố hình ảnh không mong muốn hoặc lỗi chất lượng. |
| `images` / `image_urls` | `array` | Không | - | Mảng URL hoặc đối tượng `{url, role/type}` (1 = đầu, 2 = đầu & cuối). v3 hỗ trợ `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` chỉ khung đầu/cuối (không ảnh tham chiếu). |
| `videos` | `array` | Không | - | **(Độc quyền v3-omni)** Mảng liên kết/đối tượng video tham chiếu. |
| `resolution` | `string` | Không | `"720p"` | Độ phân giải: v3 chọn `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` bản chính `"1080p"`, `"480p"` tự động bật chế độ nháp. |
| `ratio` | `string` | Không | `"16:9"` | Tỷ lệ video: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` hỗ trợ thêm `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Không | `5` | Thời lượng (số nguyên giây: v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | Không | `false` | **(kling-4.5 tùy chọn)** Tự bật khi chọn `"480p"`, `true` tường minh vẫn tương thích; bỏ qua khi nâng cấp. |
| `draft_id` / `draft_task_id` | `string` | Không | - | **(kling-4.5)** ID bản nháp khi nâng cấp `1080p` (`draft_id` chính thức, tương thích `draft_task_id`; nhận `id` hoặc `/tasks` `outputs[0].id`; cấm truyền `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | Không | `false` | `true` tạo hiệu ứng âm thanh đi kèm / `false` tắt tiếng. |
| `camera_control` | `object` | Không | - | Điều khiển ống kính. Có thể chứa `pan`, `tilt`, `zoom`, `roll`, v.v. |

---

## 4. Ví dụ kết quả trả về (200 OK)

* **Phản hồi gửi tác vụ**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Phản hồi truy vấn kết quả (Đã hoàn thành)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
