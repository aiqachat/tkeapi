# Tạo ảnh Gemini

Tương thích OpenAI: `POST /v1/images/generations`. Đường dẫn gốc chính thức: `POST /v1/models/{model}:generateContent` (tương thích `/v1beta/models/{model}:generateContent`). [API Tạo ảnh](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Ví dụ mã nguồn gửi tác vụ tạo ảnh (POST)

* **HTTP Method**: `POST`
* **Đường dẫn yêu cầu**: `https://{{domain}}/v1/images/generations`
* **Header xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo ảnh từ văn bản cổ điển (Kiểm soát tỷ lệ và độ phân giải)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Khu vườn Nhật Bản ngập tràn ánh nắng, hoa anh đào rơi, ao nước trong vắt, hiệu ứng ánh sáng và bóng đổ siêu chi tiết, phong cách anime Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Tạo ảnh từ ảnh (Image-to-Image) / Tạo ảnh từ ảnh tham chiếu

Công cụ tạo ảnh Gemini hỗ trợ truyền URL ảnh trực tiếp trên mạng hoặc dữ liệu `data:image/png;base64,...` để thực hiện tạo ảnh từ ảnh hoặc tạo ảnh với nhiều ảnh tham chiếu.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Vẽ chú mèo này trong khung hình mang phong cách khoa học viễn tưởng hơn, thêm đôi mắt cơ khí phát sáng, phong cách cyberpunk chân thực",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Tạo ảnh với nhiều ảnh tham chiếu

Khi truyền nhiều ảnh tham chiếu, có thể dùng mảng `image_urls` (hoặc mảng `image`). Phù hợp để kết hợp nhân vật + bối cảnh, phong cách + chủ thể và các tác vụ ghép nhiều tài nguyên khác.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Tham khảo tạo hình nhân vật ở ảnh 1 và bối cảnh quán cà phê ở ảnh 2, phong cách minh họa đồng nhất, ánh sáng tự nhiên ấm áp",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Cũng hỗ trợ truyền lẫn Base64 (có thể kết hợp với URL trong cùng mảng):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Đưa nhân vật ở ảnh 1 vào nền của ảnh 2, giữ ánh sáng và bóng đổ nhất quán",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Tạo ảnh tăng cường tìm kiếm (Search Grounding)

Có thể bật tìm kiếm trực tuyến để hỗ trợ tra cứu thông tin hình ảnh mới nhất khi vẽ.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Vẽ bản thiết kế ý tưởng chiếc điện thoại thông minh mới nhất năm 2026, thể hiện màn hình trong suốt",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Gọi tạo ảnh theo định dạng Gemini gốc chính thức (POST /v1/models/{model}:generateContent)

Nếu chương trình client của bạn (như Google GenAI SDK, ComfyUI, plugin quy trình làm việc, v.v.) sử dụng cấu trúc yêu cầu gốc chính thức của Google, chỉ cần gọi trực tiếp endpoint chính thức bằng Khóa API nền tảng này:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Khu vườn Nhật Bản ngập tràn ánh nắng, hoa anh đào rơi, ao nước trong vắt, hiệu ứng ánh sáng và bóng đổ siêu chi tiết, phong cách anime Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Từ điển tham số đầy đủ

| Tham số | Kiểu | Bắt buộc | Mặc định | Mô tả và giới hạn |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Có** | - | Ví dụ: `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Có** | - | Lời nhắc mô tả hình ảnh. |
| `image` | `string / array` | Không | - | URL ảnh tham chiếu hoặc Base64 (đơn lẻ hoặc mảng). |
| `image_urls` | `array` | Không | - | Mảng URL nhiều ảnh tham chiếu; chọn một trong hai với `image`, khuyến nghị trường này khi có nhiều ảnh. |
| `ratio` | `string` | Không | `"1:1"` | Tỷ lệ khung hình: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Ưu tiên hơn `size`. |
| `resolution` | `string` | Không | `"1k"` | Mức độ phân giải: `"1k"` / `"2k"` / `"4k"`. Ưu tiên hơn `size`. |
| `size` | `string` | Không | - | Cách viết tương thích: có dấu hai chấm (như `"16:9"`) biểu thị tỷ lệ; không có dấu hai chấm (như `"1k"`) biểu thị độ phân giải. **Tuyệt đối không truyền giá trị pixel như `"1024x1024"`**. |
| `response_format` | `string` | Không | `"url"` | `"url"` hoặc `"b64_json"`. |
| `n` | `integer` | Không | `1` | Số lượng ảnh cần tạo. |
| `google_search` | `boolean` | Không | `false` | `true` bật / `false` tắt tìm kiếm Google. |
| `google_image_search` | `boolean` | Không | `false` | `true` bật / `false` tắt tìm kiếm hình ảnh hỗ trợ. |

---

## 3. Ví dụ kết quả trả về (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
