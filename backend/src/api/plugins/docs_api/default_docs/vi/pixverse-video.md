# Tạo video PixVerse V7

Mô hình tạo video PixVerse V7 (`pixverse-v7-jm`) hỗ trợ tạo video từ văn bản, từ ảnh khung hình đầu và tham chiếu đa phương thức (ảnh / video / âm thanh) qua giao thức bất đồng bộ tương thích OpenAI.

- **Tương thích OpenAI**: Gửi tác vụ `POST /v1/video/generations`, tra cứu `GET /v1/video/generations/{task_id}` (hoặc `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Thông số mặc định & Phạm vi hỗ trợ**: Mặc định `resolution: "720p"` (hỗ trợ `480p`, `720p`, `1080p`, `2k`; **không hỗ trợ `4k`**), `ratio: "16:9"` (hỗ trợ `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **không hỗ trợ `adaptive`**) và `duration: 5` (số nguyên `4`–`60` giây).
> - **Quy tắc chế độ & tư liệu**: **Không hỗ trợ khung hình cuối (`last_frame`)**. Chế độ khung đầu chỉ nhận 1 ảnh và không trộn chung với tư liệu tham chiếu. Trong `images`, 1 URL thuần mặc định là `first_frame`, từ 2 URL thuần trở lên hoặc khi kèm `videos`/`audios` sẽ tự nhận `reference_image` (nếu chỉ gửi 1 ảnh làm ảnh tham chiếu mà không có video/âm thanh, hãy khai báo rõ `{ "url": "...", "role": "reference_image" }`). Tổng số tư liệu tham chiếu ≤ 40 (ảnh ≤ 30; video ≤ 5, mỗi đoạn 3–30s và tổng ≤ 30s; âm thanh ≤ 5, mỗi đoạn 3–30s và tổng < 30s, không gửi riêng lẻ). URL công khai phải cho phép tải trực tiếp không cần xác thực.
> - **Tính phí & Thời hạn lưu**: Tính phí theo `(thời lượng xuất + tổng thời lượng video tham chiếu) × đơn giá độ phân giải` (khung đầu, ảnh và âm thanh tham chiếu không tính phí). Khi gửi `videos`, `usage` hoàn tất trả về `input_video_duration`, `output_video_duration` và tổng `duration`. Link video kết quả lưu tối đa 72 giờ; hãy tải xuống lưu trữ ngay khi hoàn tất.

---

## 1. Gửi tác vụ tạo video (POST)

### A. Văn bản thành video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Hoàng hôn bên bờ biển, sóng vỗ vào ghềnh đá, máy quay lia chậm ngang, ánh sáng điện ảnh",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Ảnh khung hình đầu thành video
> Chỉ hỗ trợ 1 ảnh khung đầu và không trộn với ảnh tham chiếu, video hay âm thanh (không hỗ trợ `last_frame`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Nhân vật quay người bước về phía máy quay dưới ánh sáng tự nhiên",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Tham chiếu đa phương thức (Ảnh + Video + Âm thanh)
> Không được chỉ gửi âm thanh; phải kết hợp cùng `images` hoặc `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Dùng nhân vật từ ảnh tham chiếu, theo chuyển động máy quay từ video tham chiếu và nhịp âm thanh trên con phố đêm mưa",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Tra cứu kết quả tác vụ (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Từ điển tham số

| Tham số | Kiểu | Bắt buộc | Mặc định | Mô tả |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Có** | - | ID mô hình, ví dụ `pixverse-v7-jm` |
| `prompt` | `string` | **Có** | - | Văn bản gợi ý, tối đa 20.000 ký tự |
| `images` / `image_urls` | `array` | Không | - | Khung đầu (1 ảnh) hoặc ảnh tham chiếu (≤ 30 ảnh, URL/Base64); 1 URL mặc định `first_frame`, 2+ hoặc kèm `videos`/`audios` mặc định `reference_image`; dùng 1 ảnh tham chiếu đơn lẻ cần truyền `role: "reference_image"`; không hỗ trợ `last_frame` |
| `videos` | `array` | Không | - | Mảng URL HTTP/HTTPS công khai của video tham chiếu (≤ 5 đoạn, mỗi đoạn 3–30s, tổng ≤ 30s) |
| `audios` | `array` | Không | - | Mảng URL HTTP/HTTPS công khai của âm thanh tham chiếu (≤ 5 đoạn, mỗi đoạn 3–30s, tổng < 30s; phải kèm `images` hoặc `videos`, không tính phí) |
| `resolution` | `string` | Không | `"720p"` | Độ phân giải: `480p`, `720p`, `1080p`, `2k` (không hỗ trợ `4k`) |
| `ratio` | `string` | Không | `"16:9"` | Tỷ lệ: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (không hỗ trợ `adaptive`) |
| `duration` | `integer` | Không | `5` | Thời lượng video xuất bằng số nguyên giây (`4`–`60`) |
| `callback_url` | `string` | Không | - | URL callback khi hoàn tất (HTTPS truy cập công khai) |

---

## 4. Ví dụ phản hồi

**Gửi tác vụ**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Hoàn tất** (ví dụ xuất 8s + video tham chiếu 6s):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

Ngay cả khi HTTP 200 trong quá trình truy vấn bất đồng bộ vẫn có thể xuất hiện `"status": "failed"`, xem chi tiết tại [Mã lỗi thường gặp của Gateway & Khắc phục sự cố]({{error_codes_href}}).