# Tạo video Seedance

Tương thích OpenAI: `POST /v1/video/generations`. Đường dẫn gốc: `/api/v3/contents/generations/tasks`. [API Tạo Video](https://www.volcengine.com/docs/82379/1520757)

## Tổng quan năng lực

| Hạng mục năng lực | Mục con | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Tạo video từ văn bản** | — | ✓ | ✓ | ✓ | ✓ |
| **Tạo video từ khung đầu** | — | ✓ | ✓ | ✓ | ✓ |
| **Tạo video từ khung đầu & cuối** | — | ✓ | ✓ | ✓ | ✓ |
| **Tham chiếu toàn phương thức** | Tham chiếu ảnh | ✓ | ✓ | ✓ | ✓ |
| **Tham chiếu toàn phương thức** | Tham chiếu video | ✓ | ✓ | ✓ | ✓ |
| **Tham chiếu toàn phương thức** | Tham chiếu âm thanh | ✓ | ✗ (cần đi kèm ảnh/video) | ✗ (cần đi kèm ảnh/video) | ✗ (cần đi kèm ảnh/video) |
| **Tham chiếu toàn phương thức** | Tham chiếu kết hợp (ảnh+âm thanh / ảnh+video / video+âm thanh / ảnh+video+âm thanh) | ✓ | ✓ | ✓ | ✓ |
| **Chỉnh sửa video** | — | ✓ | ✓ | ✓ | ✓ |
| **Kéo dài video** | — | ✓ | ✓ | ✓ | ✓ |
| **Tạo video có âm thanh** | — | ✓ | ✓ | ✓ | ✓ |
| **Giới hạn số tư liệu tham chiếu** | — | 50 (30 ảnh + 10 video + 10 âm thanh) | 15 (9 ảnh + 3 video + 3 âm thanh) | 15 (9 ảnh + 3 video + 3 âm thanh) | 15 (9 ảnh + 3 video + 3 âm thanh) |
| **Công cụ tìm kiếm mạng** | — | ✓ | ✓ | ✓ | ✓ |
| **Chế độ bản nháp (Draft)** | — | ✓ | ✗ | ✗ | ✗ |
| **Trả về khung hình cuối** | — | ✓ | ✓ | ✓ | ✓ |
| **Thông số video đầu ra** | Độ phân giải đầu ra | 480p (độ sâu màu 8-bit), 720p (8-bit), 1080p (10-bit) | 480p (8-bit), 720p (8-bit), 1080p (8-bit), 4k (10-bit) | 480p (8-bit), 720p (8-bit) | 480p (8-bit), 720p (8-bit) |
| **Thông số video đầu ra** | Tỷ lệ khung hình đầu ra | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Thông số video đầu ra** | Thời lượng đầu ra | 4~30 giây; -1 (mô hình tự động chọn thời lượng tối ưu trong phạm vi hợp lệ) | 4~15 giây; -1 (mô hình tự động chọn thời lượng tối ưu trong phạm vi hợp lệ) | 4~15 giây; -1 (mô hình tự động chọn thời lượng tối ưu trong phạm vi hợp lệ) | 4~15 giây; -1 (mô hình tự động chọn thời lượng tối ưu trong phạm vi hợp lệ) |
| **Thông số video đầu ra** | Định dạng video đầu ra | mp4, mov | mp4 | mp4 | mp4 |
| **Suy luận ngoại tuyến** | — | ✗ | ✗ | ✗ | ✗ |

## Kịch bản gọi & Ví dụ yêu cầu

Thời lượng `4`–`30` hoặc `-1`, độ phân giải `480p`/`720p`/`1080p`, tối đa 50 tham chiếu (30 ảnh + 10 video + 10 âm thanh).

| Kịch bản | Body | Ràng buộc 2.5 |
| :--- | :--- | :--- |
| Tạo từ văn bản | Chỉ `prompt` | Không có |
| Khung đầu / Khung đầu & cuối | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| Tạo từ tham chiếu | `reference_*` + `omni_reference_task_type=auto` | Video tham chiếu khuyến nghị 4–30 giây |
| Chỉnh sửa | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Kéo dài | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`; thời lượng 4–30 hoặc `-1` |
| Xem trước bản nháp (Draft) | `draft=true` | Chỉ hỗ trợ `480p` (tự động mặc định nếu bỏ qua), tính phí như 480p thường, hiệu lực 7 ngày |
| Chuyển nháp thành bản chính | `draft_task_id` + `resolution` | Tự động kế thừa Prompt & tư liệu từ bản nháp, chỉ định độ phân giải mục tiêu để tạo bản chính |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Tạo từ văn bản
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Một chú mèo con mặc áo khoác đỏ đang bắt bông tuyết trong tuyết trắng, góc quay cận cảnh điện ảnh",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` có thể đổi thành `30` hoặc `-1` (mô hình tự chọn).

### Tạo từ ảnh (Khung đầu / Khung đầu & cuối)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Khung hình chuyển từ bình minh sang cơn giông, cô gái nhìn vào ống kính nói cười, góc máy xoay vòng quanh",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Nếu chỉ cần khung đầu thì bỏ mục `last_frame`. Hai URL thuần cũng được suy luận theo khung đầu/cuối.

### Tạo từ tham chiếu
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Nhân vật đồng nhất với ảnh tham chiếu, chuyển động theo video tham chiếu, nhịp điệu khớp với âm thanh tham chiếu",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Có thể chỉ truyền ảnh, chỉ truyền video hoặc chỉ truyền âm thanh (2.5). `role` và `type` tương đương nhau.

### Chỉnh sửa video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Đổi áo khoác sang màu đỏ, giữ nguyên bố cục và chuyển động máy quay",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Kéo dài video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Tiếp nối câu chuyện, nhân vật tiếp tục bước vào con phố",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Xem trước bản nháp & Kết xuất bản chính (Draft Mode)

Seedance 2.5 hỗ trợ chế độ bản nháp hai giai đoạn: trước tiên tạo bản nháp xem trước 480p với chi phí thấp, sau khi hài lòng mới kết xuất thành video chính thức độ nét cao.

#### Giai đoạn 1: Tạo bản nháp xem trước 480p
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Một chú mèo con mặc áo khoác đỏ đang bắt bông tuyết trong tuyết trắng, góc quay cận cảnh điện ảnh",
  "draft": true
}
```
> **Gợi ý**: Khi cấu hình `"draft": true`, không cần truyền độ phân giải; hệ thống mặc định gửi ở mức `480p` và tính phí tương đương video 480p thông thường. Sau khi gửi thành công sẽ nhận được mã tác vụ bản nháp có hiệu lực trong **7 ngày**.

#### Giai đoạn 2: Tạo video chính thức độ nét cao từ bản nháp
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Gợi ý**: Truyền `draft_task_id` (nhập mã tác vụ bản nháp trong vòng 7 ngày) và `resolution` mục tiêu (như `720p` / `1080p`), mô hình sẽ tự động kế thừa Prompt, tư liệu tham chiếu, tỷ lệ khung hình và seed từ bản nháp mà không cần truyền lại tham số.

`omni_reference_task_type`: `auto` (phán đoán theo prompt, báo lỗi bất đồng bộ nếu vi phạm ràng buộc) / `edit` / `extend` (kiểm tra trước khi gửi). Prompt cần khớp với loại tác vụ (chỉnh sửa: sửa/thay thế/thêm/bớt; kéo dài: kéo dài/tiếp nối/viết tiếp).

`output_format`: `mp4` (mặc định, tương thích tốt) / `mov` (khuyên dùng cho chỉnh sửa, kéo dài và chỉnh màu hậu kỳ).

Các tham số tùy chọn thường dùng: `web_search`, `watermark`, `return_last_frame`, `seed`. Nếu đã có mảng `content` chính thức thì toàn bộ payload sẽ được chuyển tiếp nguyên trạng, không xếp chồng thêm `prompt`/`images`.

### Phản hồi (Tương thích OpenAI)

`POST /v1/video/generations` trả về ngay mã tác vụ:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` khi hoàn thành:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Lấy video thành phẩm tại `data[0].url`. `usage` là mức tiêu thụ token theo OpenAI; bằng 0 nếu upstream không trả về. Khi thất bại, `status` là `failed` kèm theo `error`.

## Từ điển tham số đầy đủ

| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | string | Có | Khuyên dùng `doubao-seedance-2-5` |
| `prompt` | string | Có | Mô tả khung hình / ý định chỉnh sửa / kéo dài |
| `images` / `image_urls` | array | Không | URL hoặc `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | Không | `{url, role: "reference_video"}` |
| `audios` | array | Không | `{url, role: "reference_audio"}`; bản 2.5 hỗ trợ chỉ dùng âm thanh |
| `resolution` | string | Không | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | Không | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | Không | 2.5: `4`–`30` hoặc `-1` (mô hình tự chọn) |
| `omni_reference_task_type` | string | Không | Loại tác vụ đa phương thức: `auto` / `edit` / `extend`. `edit`/`extend` kiểm tra ngay khi gửi; `auto` báo lỗi bất đồng bộ nếu không đạt ràng buộc |
| `output_format` | string | Không | `mp4` (mặc định) / `mov` (khuyên dùng cho chỉnh sửa & kéo dài) |
| `generate_audio` | boolean | Không | `true` tạo rãnh âm thanh (mặc định) / `false` tắt tiếng |
| `watermark` | boolean | Không | `true` thêm hình mờ / `false` không thêm (mặc định) |
| `return_last_frame` | boolean | Không | `true` trả về URL ảnh khung cuối / `false` không trả về (mặc định) |
| `web_search` | boolean | Không | `true` bật / `false` tắt tìm kiếm web (mặc định) |
| `seed` | integer | Không | Số nguyên seed ngẫu nhiên (`-1` hoặc bỏ trống là ngẫu nhiên) |
| `camera_fixed` | boolean | Không | `true` cố định góc máy / `false` chuyển động tự do (mặc định) |
| `content` | array | Không | Mảng đa phương thức chính thức, chuyển tiếp trực tiếp nếu có |
| `draft` | boolean | Không | `true` bật xem trước bản nháp 480p / `false` tạo bản chính thức (mặc định) |
| `draft_task_id` | string | Không | Mã tác vụ bản nháp được tham chiếu khi chuyển bản nháp sang bản chính (hiệu lực 7 ngày) |

`role` và `type` tương đương nhau.

---

## 2.0 trở về trước

`doubao-seedance-2-0` (cùng fast/mini): thay `model` trong các ví dụ trên bằng ID tương ứng. Thời lượng là `4`–`15` hoặc `-1`; độ phân giải đạt tới `4k` (trừ fast/mini); khung đầu không bắt buộc `adaptive`; tối đa 15 tham chiếu (9 ảnh + 3 video + 3 âm thanh), không thể chỉ truyền âm thanh.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Một chú mèo con mặc áo khoác đỏ đang bắt bông tuyết trong tuyết trắng, góc quay cận cảnh điện ảnh",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
