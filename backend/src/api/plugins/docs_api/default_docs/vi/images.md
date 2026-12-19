# API Tạo & Chỉnh sửa Ảnh

Giao diện tạo ảnh tương thích OpenAI. Gọi theo các tham số và ví dụ bên dưới.

### 1. Tạo ảnh (Image Generations)
* **Đường dẫn**: `/v1/images/generations`
* **Phương thức yêu cầu**: `POST`

#### Giải thích các tham số yêu cầu chính
| Tên tham số | Kiểu dữ liệu | Bắt buộc | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Có | Tên mô hình tạo ảnh, ví dụ: `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Có | Lời nhắc văn bản mô tả hình ảnh mong muốn |
| `n` | `integer` | Không | Số lượng ảnh tạo (mặc định `1`. Lưu ý: Volcengine Seedream 5.0 Flash / Pro chỉ hỗ trợ tạo đơn ảnh `n=1`; để tạo bộ nhiều ảnh cần dùng `seedream-5.0-lite` hoặc 4.5) |
| `size` | `string` | Không | Kích thước pixel (như `1024x1024`, `1536x1024`, `1024x1536`, `auto`), chọn một trong hai với `resolution` |
| `resolution` | `string` | Không | Mức độ phân giải: `1k` / `2k` / `4k` (tùy model), chọn một trong hai với `size` |
| `response_format` | `string` | Không | `url` (mặc định) hoặc `b64_json`. Gateway sẽ tự động thích ứng với upstream và trả về URL ảnh hoặc dữ liệu Base64 theo yêu cầu |
| `output_format` | `string` | Không | Định dạng ảnh: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | Không | `true` thêm hình mờ / `false` không thêm (mặc định theo model nếu bỏ trống) |
| `web_search` | `boolean` | Không | `true` bật / `false` tắt tìm kiếm web (mặc định `false`; áp dụng cho Volcengine/Gemini) |
| `ratio` | `string` | Không | Tỷ lệ khung hình: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (áp dụng cho Gemini/Kling) |
| `image` | `string / array` | Không | URL ảnh tham chiếu hoặc mảng URL cho tạo ảnh từ ảnh (mở rộng giao thức OpenAI, cho phép truyền liên kết ảnh mạng, hỗ trợ một hoặc nhiều ảnh) |
| `image_urls` | `array` | Không | Mảng URL ảnh tham chiếu cho tạo ảnh từ ảnh. Dùng khi chỉ định nhiều ảnh tham chiếu, bắt buộc phải là định dạng mảng |

> Xem chi tiết về Ảnh Alibaba Qwen (`qwen-image-3.0-pro`) tại **[Tạo ảnh Qwen]({{doc:wan-image}})**.

#### Ví dụ gọi Curl tạo ảnh (Tạo ảnh từ văn bản)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Một chú mèo phi hành gia đang trôi nổi ngoài không gian, phong cách cyberpunk chân thực",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Ví dụ phản hồi (Trả về trực tiếp URL ảnh)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Chỉnh sửa ảnh và Vẽ lại cục bộ (Image Edits)
* **Đường dẫn**: `/v1/images/edits`
* **Phương thức yêu cầu**: `POST`

Hỗ trợ truyền ảnh gốc (`Image`) và mặt nạ (`Mask`), kết hợp với prompt để xóa và vẽ lại cục bộ. Tương thích hai cách truyền tham số sau:

#### A. Cách truyền tham số JSON tối giản (Truyền trực tiếp URL ảnh mạng)
Đây là tính năng mở rộng thêm của Gateway nhằm đơn giản hóa việc phát triển. Bạn không cần xử lý tải lên luồng tệp multipart phức tạp mà có thể truyền trực tiếp URL mạng của ảnh trong JSON Payload.
*Ví dụ gọi API:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Thêm một chiếc mũ len dệt kim màu đỏ vào vùng được tô mặt nạ và giữ ánh sáng bóng đổ nhất quán với môi trường nền",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. Cách truyền tham số Form-Data tiêu chuẩn OpenAI (Tải lên tệp nhị phân cục bộ)
Tương thích hoàn toàn với đặc tả gốc chính thức của OpenAI, phù hợp cho tình huống client trực tiếp tải lên ảnh cục bộ.
*Ví dụ gọi API:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Thêm một chiếc mũ len dệt kim màu đỏ vào vùng được tô mặt nạ và giữ ánh sáng bóng đổ nhất quán với môi trường nền" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Tạo ảnh từ ảnh (Image-to-Image) và Tạo ảnh với nhiều ảnh tham chiếu
Có thể truyền ảnh tham chiếu qua `image` hoặc `image_urls` để tạo ảnh từ ảnh / tham chiếu nhiều ảnh (`role` và `type` tương đương nhau):

* **Tạo ảnh từ một ảnh** (chỉ truyền 1 ảnh):
  Dùng làm một ảnh tham chiếu duy nhất cho tác vụ tạo ảnh từ ảnh.
  *Ví dụ gọi API:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Đổi màu lông của chú mèo này thành màu vàng kim, phong cách chân thực",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Tạo ảnh tham chiếu nhiều ảnh / chủ thể** (truyền nhiều ảnh):
  Dùng làm tham chiếu nhiều ảnh / tham chiếu chủ thể.
  *Ví dụ gọi API:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Hòa nhập nhân vật trong ảnh 1 vào khung cảnh đường phố cyberpunk của ảnh 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Khai báo vai trò ảnh tường minh (Tùy chọn)**:
  Nếu bạn muốn chỉ định chính xác mục đích của từng ảnh, có thể truyền các phần tử dưới dạng đối tượng có trường `role` hoặc `type` tương đương:
  *Ví dụ gọi API:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Vẽ lại khung hình tham khảo theo nhân vật ở ảnh 1",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
