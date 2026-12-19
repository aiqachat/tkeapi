# Tạo ảnh Kling

Tương thích OpenAI: `POST /v1/images/generations`. Đường dẫn gốc: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Ví dụ mã nguồn gửi tác vụ tạo ảnh (POST)

* **HTTP Method**: `POST`
* **Đường dẫn yêu cầu**: `https://{{domain}}/v1/images/generations`
* **Header xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo ảnh từ văn bản cổ điển (Kiểm soát tỷ lệ và Prompt phủ định)

Bạn có thể kiểm soát kết quả tạo bằng cách chỉ định tỷ lệ, độ phân giải và prompt phủ định.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Đường phố đô thị sầm uất, ánh đèn neon đêm mưa phản chiếu trên mặt đường trơn ướt, phong cách khoa học viễn tưởng chân thực, ánh sáng yếu chuẩn điện ảnh, độ phân giải 4K",
    "negative_prompt": "chất lượng thấp, mờ nhòe, hỏng giải phẫu, biến dạng, xấu xí",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Tạo ảnh từ ảnh và Tham chiếu nhiều ảnh chủ thể (Image-to-Image / Subject Image)

Truyền `image` / `image_urls` để tạo ảnh từ ảnh hoặc tham chiếu chủ thể (1 ảnh là tạo ảnh từ ảnh, nhiều ảnh là tham chiếu chủ thể).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Vẽ lại tạo hình nhân vật hoạt hình từ ảnh 1 hòa nhập vào khung cảnh nền, giữ nguyên tư thế chuyển động",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Từ điển tham số đầy đủ

| Tham số | Kiểu | Bắt buộc | Mặc định | Mô tả và giới hạn |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Có** | - | Mô hình tạo ảnh, ví dụ `kling-v3-omni`. |
| `prompt` | `string` | **Có** | - | Lời nhắc mô tả hình ảnh, tối đa 2.000 ký tự. |
| `negative_prompt` | `string` | Không | - | Prompt phủ định. |
| `ratio` / `aspect_ratio` | `string` | Không | `"1:1"` | Tỷ lệ khung hình. Tùy chọn `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Không | `"1k"` | Mức độ phân giải: `"1k"` / `"2k"`. |
| `image` | `string / array` | Không | - | URL ảnh tham chiếu (chuỗi hoặc mảng). |
| `image_urls` | `array` | Không | - | Mảng URL ảnh tham chiếu. |
| `n` | `integer` | Không | `1` | Số lượng ảnh tạo, thường từ `1`–`4`. |
| `watermark` | `boolean` | Không | `false` | `true` thêm hình mờ / `false` không thêm. |
| `response_format` | `string` | Không | `"url"` | `"url"` hoặc `"b64_json"`. |

---

## 3. Ví dụ kết quả trả về (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
