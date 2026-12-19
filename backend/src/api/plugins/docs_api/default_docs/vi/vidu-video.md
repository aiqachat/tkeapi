# Tạo video Vidu

Mô hình video chủ lực của Vidu `viduq4-preview` tập trung vào **tạo video từ ảnh chất lượng cao (dẫn hướng khung đầu) và tạo video tham chiếu đa chủ thể/âm thanh (reference2video)**.

Nền tảng hỗ trợ đầy đủ cả hai luồng tích hợp:
* **Giao thức tương thích OpenAI**: Gửi `POST /v1/video/generations`, truy vấn `GET /v1/video/generations/{task_id}`;
* **Giao thức gốc chính thức Vidu**: Gửi `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, truy vấn `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Lưu ý giới hạn khả năng mô hình**:
> `viduq4-preview` chuyên về tạo video từ ảnh và tham chiếu chủ thể chất lượng cao, **không hỗ trợ tạo video thuần từ văn bản (text2video) và tạo video theo khung đầu-cuối (start-end2video)**.
> * Khi gửi yêu cầu, bắt buộc cung cấp ít nhất 1 ảnh tham chiếu trong `images`;
> * Nếu cần tạo video thuần từ văn bản hoặc kiểm soát chuyển tiếp khung đầu-cuối, vui lòng chọn mô hình Vidu hỗ trợ tính năng tương ứng (như `viduq2`, v.v.) và gọi endpoint tương ứng (như `POST /ent/v2/text2video` hoặc `POST /ent/v2/start-end2video`).

---

## 1. Ví dụ mã nguồn gửi tác vụ tạo video (POST)

* **HTTP Method**: `POST`
* **Header xác thực**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Tạo video từ ảnh kinh điển (Dẫn hướng khung đầu)
Truyền 1 ảnh làm khung đầu video, mô hình dựa theo prompt để điều khiển khung hình tạo chuyển động và góc máy tự nhiên chân thực.

**Gọi qua giao thức tương thích OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Cô gái trong hình quay đầu mỉm cười, làn gió nhẹ thổi bay mái tóc, bóng cây đung đưa, ánh sáng chất lượng điện ảnh, chuyển động chân thực tự nhiên",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Gọi qua endpoint gốc chính thức Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Cô gái trong hình quay đầu mỉm cười, làn gió nhẹ thổi bay mái tóc, bóng cây đung đưa, ánh sáng chất lượng điện ảnh, chuyển động chân thực tự nhiên",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Tạo video tham chiếu đa chủ thể & đầu vào âm thanh (reference2video)
Truyền 1 hoặc nhiều ảnh tham chiếu chủ thể/nhân vật, đồng thời có thể truyền liên kết âm thanh tham chiếu `audios` (tương thích OpenAI) hoặc `sounds` (gốc Vidu) để dẫn hướng động tác và không khí âm thanh cho video.

**Gọi qua giao thức tương thích OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Tham chiếu tạo hình nhân vật chính ở ảnh 1, múa kiếm trong rừng trúc cổ phong, động tác chuẩn xác bay bổng, khớp với nhịp điệu bản nhạc nền",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Gọi qua endpoint gốc chính thức Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Tham chiếu tạo hình nhân vật chính ở ảnh 1, múa kiếm trong rừng trúc cổ phong, động tác chuẩn xác bay bổng, khớp với nhịp điệu bản nhạc nền",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Truy vấn kết quả tác vụ (GET)

* **Endpoint truy vấn gốc chính thức**: `/ent/v2/tasks/{id}/creations`
* **Endpoint truy vấn tương thích OpenAI**: `/v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`

### Ví dụ gọi
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Từ điển tham số đầy đủ

| Tham số tương thích OpenAI | Tham số gốc chính thức Vidu | Kiểu | Bắt buộc | Mặc định | Mô tả & Giới hạn |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Có** | - | Tên mô hình tạo video, truyền `viduq4-preview`, v.v. |
| `images` / `image_urls` | `images` | `array` | **Có** | - | Mảng URL ảnh tham chiếu. Dùng để cung cấp ảnh khung đầu (`img2video` truyền 1 ảnh) hoặc ảnh tham chiếu chủ thể (`reference2video` truyền 1 đến nhiều ảnh). (Lưu ý: `viduq4-preview` không hỗ trợ khung đầu-cuối) |
| `prompt` | `prompt` | `string` | Không | - | Văn bản mô tả động tác khung hình và chuyển động máy quay. |
| `audios` | `sounds` | `array` | Không | - | Mảng liên kết âm thanh tham chiếu (tính năng riêng của `reference2video`). |
| `resolution` | `resolution` | `string` | Không | `"540p"` | Độ phân giải video, tùy chọn `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Không | `"16:9"` | Tỷ lệ video. Tùy chọn `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | Không | `5` | Thời lượng tạo (giây), hỗ trợ 3, 5, 8, v.v. |
| `generate_audio` | `audio` | `boolean` | Không | `false` | `true` tạo hiệu ứng/nhạc nền / `false` tắt tiếng. |
| - | `off_peak` | `boolean` | Không | `false` | `true` tạo giờ thấp điểm (chi phí thấp hơn) / `false` ưu tiên bình thường. |
| `seed` | `seed` | `integer` | Không | - | Số nguyên seed ngẫu nhiên (`0` hoặc bỏ trống là ngẫu nhiên, cùng giá trị tái lập được). |

---

## 4. Ví dụ kết quả trả về (200 OK)

* **Phản hồi gửi tác vụ gốc chính thức (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "Cô gái trong hình quay đầu mỉm cười...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Phản hồi truy vấn gốc chính thức (Đã hoàn thành) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
