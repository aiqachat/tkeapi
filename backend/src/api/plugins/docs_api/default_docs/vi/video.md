# Giao diện Tạo Video

Giao diện video bất đồng bộ tương thích OpenAI `/v1/video/generations`. Đa số mô hình video hoạt động bất đồng bộ: **gửi tác vụ** trước, sau đó **truy vấn kết quả**.

### 1. Gửi tác vụ tạo video
* **Đường dẫn**: `/v1/video/generations`
* **Phương thức yêu cầu**: `POST`

#### Mô tả tham số cốt lõi
| Tên tham số | Kiểu dữ liệu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Có | Tên mô hình tạo video, ví dụ `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Có | Văn bản mô tả chuyển động và khung hình video |
| `negative_prompt` | `string` | Không | Prompt phủ định để tránh các yếu tố hình ảnh không mong muốn |
| `images` / `image_urls` | `array` | Không | Mảng đối tượng/liên kết ảnh tham chiếu (`image_urls` có tác dụng giống hệt `images`). Hỗ trợ HTTP URL hoặc Base64. 1 ảnh thường làm khung đầu, 2 ảnh hỗ trợ chỉ định khung đầu & cuối, 3 ảnh trở lên dùng cho tham chiếu nhiều ảnh (Kling/Volcengine, v.v.) |
| `videos` | `array` | Không | Mảng liên kết video tham chiếu, dùng để tạo video từ video hoặc điều khiển chuyển động (như tham chiếu video Kling Omni / tham chiếu video Bytefor) |
| `audios` | `array` | Không | Mảng liên kết âm thanh tham chiếu, dùng để cung cấp nhạc nền hoặc âm thanh tham chiếu (như Volcengine Ark / Bytefor, v.v.) |
| `files` | `array` | Không | URL tệp tham chiếu (Wan, v.v.; role mặc định `file`) |
| `links` | `array` | Không | URL trang web tham chiếu (Wan, v.v.; role mặc định `link`) |
| `resolution` | `string` | Không | Mức độ phân giải: `480p` / `720p` / `1080p` / `2k` / `4k` (tự thích ứng chuẩn nhà cung cấp) |
| `ratio` | `string` | Không | Tỷ lệ khung hình: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (tự thích ứng; Seedance 2.5 khung đầu/sửa/kéo dài bắt buộc `adaptive`) |
| `duration` | `integer` | Không | Thời lượng (số nguyên giây, vd. `5`, `10`; Seedance 2.5 hỗ trợ `4`–`30` hoặc `-1` tự động, 2.0 là `4`–`15` hoặc `-1`) |
| `generate_audio` | `boolean` | Không | `true` tạo hiệu ứng/lồng tiếng / `false` tắt tiếng (mặc định theo model nếu bỏ trống) |
| `watermark` | `boolean` | Không | `true` thêm hình mờ / `false` không thêm (mặc định `false`; áp dụng Volcengine/Bailian/Kling/MiniMax) |
| `web_search` | `boolean` | Không | `true` bật / `false` tắt tìm kiếm web (mặc định `false`; áp dụng Volcengine) |
| `seed` | `integer` | Không | Số nguyên seed ngẫu nhiên (vd. `12345`, cùng giá trị tái lập cảnh tương tự; `-1` hoặc bỏ trống là ngẫu nhiên) |

> Chi tiết về video Alibaba Wan (`wan3.0-video`) và `files`/`links`, vui lòng xem **"Tạo video WAN"**; với **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`), xem **"Tạo video HappyWan"**; với **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`), xem **"Tạo video PixVerse"**.

#### Ví dụ gửi tác vụ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Đẩy mở cánh cổng cổ điển châu Âu, hé lộ lâu đài kỳ ảo giữa biển mây trước mắt, góc quay flycam, chi tiết chuẩn 4K",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Phản hồi khi gửi (Lấy Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Truy vấn thăm dò kết quả tác vụ
* **Đường dẫn**: `/v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`
* **Phương thức yêu cầu**: `GET`

#### Ví dụ phản hồi truy vấn (Tạo thành công)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Hủy tác vụ video
* **Đường dẫn**: `/v1/video/generations/{task_id}` hoặc `/v1/tasks/{task_id}`
* **Phương thức yêu cầu**: `DELETE`
* **Mô tả**: Hủy tác vụ chưa hoàn thành. Với ComfyUI trên trang này: chỉ hoàn trả phần tạm giữ đã đóng băng sau khi node xác nhận đã dừng và chưa xuất video; nếu đã tạo thành công, việc hủy sẽ thất bại và tính phí như bình thường. Với Volcengine Ark, vui lòng dùng endpoint gốc `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Hướng dẫn chỉ định loại ảnh cho ảnh đa phương thức (images)
Khi thực hiện "Tạo video từ ảnh" hoặc "Tạo video tham chiếu nhiều ảnh", gateway cung cấp giao diện đa phương thức tương thích OpenAI cực kỳ linh hoạt. Bạn có thể truyền một hoặc nhiều ảnh qua tham số `images` (hoặc `image_urls`) và hỗ trợ hai cách sau để chỉ định vai trò của ảnh trong quá trình tạo video (như khung đầu, khung cuối, ảnh tham chiếu):

#### ① Chế độ suy luận số lượng thông minh (Chế độ tối giản)
Nếu bạn chỉ truyền **danh sách chuỗi URL ảnh thuần**, gateway sẽ tự động suy luận thông minh loại ảnh dựa trên số lượng ảnh bạn truyền vào:
* **Chỉ truyền 1 ảnh**: Hệ thống tự động nhận diện là **Khung hình đầu video (First Frame / Start Frame)**.
* **Truyền đúng 2 ảnh**: Ảnh thứ nhất tự động nhận diện là **Khung đầu**, ảnh thứ hai tự động nhận diện là **Khung cuối (Last Frame / End Frame)**.
* **Truyền từ 3 ảnh trở lên**: Tất cả đều tự động nhận diện là **Ảnh tham chiếu nhiều ảnh (Reference Image)**.

*Ví dụ gọi API:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Khung hình chuyển tiếp mượt mà từ ảnh thứ nhất sang bối cảnh cổ phong ở ảnh thứ hai",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Chế độ khai báo vai trò tường minh (Chế độ nâng cao)
Nếu bạn muốn kiểm soát chính xác vai trò của từng ảnh, hoặc khi chỉ truyền 1 ảnh nhưng muốn chỉ định là khung cuối hay ảnh tham chiếu, có thể viết phần tử mảng thành **đối tượng có trường `role` (hoặc `type`)**:
* **Chỉ định khung đầu**: `"role": "first_frame"` hoặc `"role": "first"`
* **Chỉ định khung giữa**: `"role": "middle_frame"` (chế độ tạo nhiều khung hình chính, như Kling 4.0)
* **Chỉ định khung cuối**: `"role": "last_frame"`, `"role": "last"` hoặc `"role": "tail"` (ưu tiên `"last_frame"`)
* **Chỉ định ảnh tham chiếu**: `"role": "refer_image"` hoặc `"role": "reference_image"`

*Ví dụ gọi API:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Một chú chó Husky đang chạy",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Truyền tham số theo quy ước vai trò ở trên.