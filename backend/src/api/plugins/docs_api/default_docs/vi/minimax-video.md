# Tạo video MiniMax

Tương thích OpenAI: `POST /v1/video/generations`. Đường dẫn gốc: `/v2/video_generation`. [API Tạo Video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 hỗ trợ tạo video từ văn bản, tạo video từ ảnh khung đầu/cuối và tạo video tham chiếu đa phương thức (ảnh/video/âm thanh). Hiện hỗ trợ hai phương thức gọi:

- Tương thích OpenAI: gửi qua `POST /v1/video/generations`, truy vấn kết quả qua `GET /v1/video/generations/{task_id}`
- Nguyên bản chính thức MiniMax: gửi qua `POST /v2/video_generation`, truy vấn kết quả qua `GET /v2/query/video_generation/{task_id}`

> **Chế độ loại trừ lẫn nhau**: Không thể dùng chung tạo video từ khung đầu/cuối (`first_frame`/`last_frame`) với tạo video theo tham chiếu (`reference_image`/`reference_video`/`reference_audio`).

---

## 1. Tích hợp tương thích OpenAI (POST)

* **HTTP Method**: `POST`
* **Đường dẫn yêu cầu**: `https://{{domain}}/v1/video/generations`
* **Header xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo video từ văn bản

Với kịch bản tạo video từ văn bản, `ratio` là bắt buộc và không được đặt là `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Trailer opera không gian hoành tráng: nữ hạm trưởng đứng một mình trước cửa sổ quan sát khi hạm đội nhảy bước biến mất, cầu tàu rung chuyển, bỏ lại cô ở phía sau",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Tạo video từ ảnh (Khung đầu / Khung đầu & Khung cuối)

1 ảnh mặc định là khung đầu; 2 ảnh mặc định là khung đầu + khung cuối. Bạn cũng có thể chỉ định tường minh `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Ống kính tiến lại gần nhân vật ở hậu cảnh, hơi nước từ tô mì ramen bốc lên dày hơn, chuyển động tự nhiên mượt mà",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Ví dụ chỉ định vai trò tường minh:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Nhân vật từ từ quay người mỉm cười, ống kính đẩy nhẹ vào gần",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Tạo video tham chiếu nhiều ảnh

Sử dụng `role: "reference_image"` (có thể dùng trường tương đương `type`). Khi ở chế độ tham chiếu, không được truyền thêm khung đầu/cuối.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Tham khảo ngoại hình nhân vật ở ảnh 1 và bối cảnh quán cà phê ở ảnh 2, góc máy cần cẩu di chuyển mượt mà, nhân vật bưng cà phê ngồi xuống",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Tạo video tham chiếu đa phương thức Ảnh + Video + Âm thanh

Cần tối thiểu một ảnh tham chiếu hoặc một video tham chiếu; không hỗ trợ chỉ truyền âm thanh.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Nhân vật nói: Thuận theo gió mà đi, sống trọn khoảnh khắc hiện tại. Âm sắc theo âm thanh tham chiếu, động tác theo video tham chiếu",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Kết quả truy vấn tương thích OpenAI (GET)

* **Đường dẫn yêu cầu**: `/v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Ví dụ định tuyến gốc chính thức MiniMax

Định tuyến gốc phù hợp với các client đã tích hợp theo SDK / payload yêu cầu chính thức của MiniMax; chỉ cần thay Base URL và thông tin xác thực mà không cần viết lại sang định dạng tương thích OpenAI.

### A. Gửi tác vụ nguyên bản

* **Đường dẫn yêu cầu**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Đêm mưa đèn neon đô thị, ống kính từ từ tiến vào, nhân vật quay đầu nhìn về phía ống kính" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Truy vấn tác vụ nguyên bản

* **Đường dẫn yêu cầu**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Từ điển tham số đầy đủ

| Tên tham số | Kiểu | Bắt buộc | Mặc định | Mô tả & Giới hạn |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Có** | - | Mô hình video; trên kênh V2 hiện là `MiniMax-H3` (lấy theo tên mô hình niêm yết thực tế trên nền tảng). |
| `prompt` | `string` | Bắt buộc với tương thích OpenAI | - | Mô tả văn bản. Dùng khi gọi qua tuyến tương thích OpenAI. |
| `images` / `image_urls` | `array` | Không | - | URL ảnh hoặc `{url, role}`. Mặc định: 1 ảnh→`first_frame`, 2 ảnh→khung đầu/cuối, 3+→`reference_image`. Vai trò dùng `first_frame`/`last_frame`/`reference_image` (`type` tương đương). Tối đa 9 ảnh tham chiếu. |
| `videos` | `array` | Không | - | URL hoặc đối tượng video tham chiếu; mặc định `role=reference_video`, tối đa 3 đoạn, mỗi đoạn khoảng 2–15s, tổng thời lượng ≤15s. |
| `audios` | `array` | Không | - | Âm thanh tham chiếu; mặc định `role=reference_audio`, tối đa 3 đoạn; không thể dùng làm tham chiếu duy nhất. |
| `content` | `array` | Khuyên dùng cho tuyến gốc | - | Mảng đa phương thức; nếu tồn tại đồng thời với trường phẳng thì ưu tiên theo `content`. Phù hợp cho tuyến gốc chính thức MiniMax. |
| `resolution` | `string` | **Có*** | - | `768P` hoặc `2K`. |
| `duration` | `integer` | **Có*** | - | Số giây video tạo ra, tùy chọn `4`–`15`. |
| `ratio` | `string` | Có điều kiện | - | Tạo từ văn bản bắt buộc và khác `adaptive`: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Tạo từ ảnh do ảnh đầu vào quyết định (`adaptive`). Tạo từ tham chiếu tùy chọn, mặc định `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | Không | `false` | `true` thêm hình mờ / `false` không thêm (hai trường tương đương). |
| `callback_url` | `string` | Không | - | Địa chỉ callback nhận trạng thái tác vụ. |

\* Vui lòng truyền `resolution` / `duration` một cách tường minh.

---

## 5. Ví dụ kết quả trả về

* **Phản hồi gửi tác vụ**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Phản hồi truy vấn kết quả (Đã hoàn thành)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
