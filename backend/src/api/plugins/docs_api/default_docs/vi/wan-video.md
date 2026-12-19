# Tạo video WAN

Tương thích OpenAI: `POST /v1/video/generations`. Đường dẫn gốc: `/api/v1/services/aigc/video-generation/video-synthesis`. [API Tạo Video](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Gửi tác vụ: `POST /v1/video/generations`
- Truy vấn kết quả: `GET /v1/video/generations/{task_id}` hoặc `GET /v1/tasks/{task_id}`

> **Chế độ loại trừ lẫn nhau**: Không thể dùng chung khung đầu/cuối (`first_frame` / `last_frame`) với tư liệu loại tham chiếu (`reference_*`, `file`, `link`).

---

## 1. Tích hợp tương thích OpenAI (POST)

* **Đường dẫn**: `https://{{domain}}/v1/video/generations`
* **Xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo video từ văn bản

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Một chú chó Golden Retriever chạy giữa thảm lá thu vàng rực, quay chậm điện ảnh, ánh nắng xuyên qua tán rừng",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Tạo video từ ảnh (Khung đầu / Khung đầu & Khung cuối)

1 ảnh → khung đầu; 2 ảnh → khung đầu & cuối. Cũng có thể chỉ định tường minh `{ "url", "role" }` (`role` có thể viết thành `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Ống kính từ từ tiến lại gần, nhân vật quay người tự nhiên, ánh sáng và bóng đổ liền mạch",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Tạo video tham chiếu nhiều ảnh

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Tham khảo ngoại hình nhân vật ở ảnh 1 và cảnh đường phố ở ảnh 2, quay theo mượt mà, nhân vật bước đi tự nhiên",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Tham chiếu đa phương thức Ảnh + Video + Âm thanh

Cần tối thiểu một ảnh tham chiếu hoặc một video tham chiếu; **không thể chỉ truyền âm thanh**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Động tác nhân vật đi theo video tham chiếu, khẩu hình khớp với âm thanh tham chiếu",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Tham chiếu Tệp / Liên kết Trang web

`files` và `links` là các trường mở rộng phẳng của OpenAI; mặc định ánh xạ sang role `file` và `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Tạo video thuyết trình dựa trên nội dung tài liệu tham chiếu và trang sản phẩm",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Kết quả truy vấn (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Từ điển tham số tương thích OpenAI

| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Có | Ví dụ `wan3.0-video` |
| `prompt` | `string` | Có | Mô tả văn bản |
| `images` / `image_urls` | `array` | Không | Xem "Định dạng đa phương tiện" và bảng role bên dưới |
| `videos` | `array` | Không | Video tham chiếu; role mặc định `reference_video` |
| `audios` | `array` | Không | Âm thanh tham chiếu; role mặc định `reference_audio`; không thể dùng làm tham chiếu duy nhất |
| `files` | `array` | Không | URL tệp tham chiếu; role mặc định `file` |
| `links` | `array` | Không | URL trang web tham chiếu; role mặc định `link` |
| `resolution` / `size` | `string` | Không | Mức độ phân giải: `480P` / `720P` / `1080P` (`size` tự chuyển chữ hoa) |
| `ratio` | `string` | Không | Tỷ lệ khung hình: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Không | Thời lượng (số nguyên giây, vd. `5`, `10`, mặc định `5`) |

**Định dạng đa phương tiện** (áp dụng chung cho `images` / `videos` / `audios` / `files` / `links`):

- Chuỗi URL thuần: `"https://..."`
- Đối tượng kèm role: `{ "url": "https://...", "role": "reference_image" }` (`role` có thể viết thành `type`)

**`role` mặc định theo số lượng `images`** (khi không chỉ định tường minh):

| Số lượng | role mặc định |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Tất cả `reference_image` |

**Tất cả giá trị `role`**:

| role | Trường nguồn | Mô tả |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Khung đầu |
| `last_frame` | `images` / `image_urls` | Khung cuối |
| `reference_image` | `images` / `image_urls` | Ảnh tham chiếu |
| `reference_video` | `videos` | Video tham chiếu (mặc định của Wan) |
| `reference_audio` | `audios` | Âm thanh tham chiếu |
| `file` | `files` | Tệp tham chiếu |
| `link` | `links` | Trang web tham chiếu |

---

## 4. Tuyến gốc Alibaba Bailian (Tóm tắt)

| Năng lực | Đường dẫn |
| :--- | :--- |
| Gửi tạo video | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Truy vấn tác vụ | `GET /api/v1/tasks/{task_id}` |

Payload đã chứa sẵn cấu trúc `input` / `parameters` chính thức có thể được chuyển tiếp nguyên trạng; tác vụ bất đồng bộ cần `X-DashScope-Async: enable`.

---

## 5. Ví dụ trả về

**Gửi yêu cầu**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Hoàn thành**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

Ngay cả khi HTTP 200 trong quá trình truy vấn bất đồng bộ vẫn có thể xuất hiện `"status": "failed"`, xem chi tiết tại [Mã lỗi thường gặp của Gateway & Khắc phục sự cố]({{error_codes_href}}).
