# Tạo ảnh Qwen

Tương thích OpenAI: `POST /v1/images/generations`. Đường dẫn gốc: `/api/v1/services/aigc/multimodal-generation/generation`. [API Tạo ảnh](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Lấy Model ID chính xác theo "Danh sách Mô hình Mở" của nền tảng. Trên tuyến tương thích OpenAI, hãy dùng **`prompt` + `image` / `image_urls`**; không hỗ trợ `messages`, `style`, `quality`.

---

## 1. Tích hợp tương thích OpenAI (POST)

* **Đường dẫn**: `https://{{domain}}/v1/images/generations`
* **Xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo ảnh từ văn bản

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Cảnh đêm thành phố cyberpunk, phản chiếu ánh đèn neon, chân thực siêu nét, bố cục điện ảnh",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Tham chiếu ảnh đơn / Tạo ảnh từ ảnh

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Nhân vật trong ảnh tham chiếu đứng bên cửa sổ thư viện nhìn ra xa, ánh sáng tự nhiên mang cảm giác điện ảnh",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Tạo ảnh với nhiều ảnh tham chiếu

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Sử dụng ngoại hình nhân vật ở ảnh 1 và không khí bối cảnh ở ảnh 2, phong cách minh họa thống nhất, ánh sáng tự nhiên tông ấm",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Prompt phủ định

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Cảnh đêm thành phố cyberpunk, phản chiếu ánh đèn neon, chân thực siêu nét",
    "negative_prompt": "mờ nhòe, chất lượng thấp, biến dạng, hình mờ",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Từ điển tham số tương thích OpenAI

| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Có | Ví dụ `qwen-image-3.0-pro` |
| `prompt` | `string` | Có | Mô tả khung hình |
| `negative_prompt` | `string` | Không | Prompt phủ định |
| `image` | `string / array` | Không | URL ảnh tham chiếu; chuỗi đơn hoặc mảng URL |
| `image_urls` | `array` | Không | Mảng URL tham chiếu nhiều ảnh (tương đương mảng `image`, chọn một trong hai) |
| `size` | `string` | Không | Ví dụ `1024*1024`, `1280*720`; `1024x1024` tự động chuyển thành `*` |
| `n` | `integer` | Không | Số lượng ảnh tạo ra, mặc định `1` |
| `response_format` | `string` | Không | `url` (mặc định, liên kết ảnh) hoặc `b64_json` (mã hóa Base64) |

---

## 3. Tuyến gốc Alibaba Bailian (Tóm tắt)

| Năng lực | Đường dẫn |
| :--- | :--- |
| Gửi tạo ảnh | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Truy vấn bất đồng bộ | `GET /api/v1/tasks/{task_id}` |

Payload đã chứa sẵn cấu trúc `input` / `parameters` chính thức có thể được chuyển tiếp nguyên trạng; tác vụ bất đồng bộ cần header `X-DashScope-Async: enable`.

---

## 4. Ví dụ trả về (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
