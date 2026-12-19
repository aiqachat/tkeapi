# Tạo ảnh Seedream

Tương thích OpenAI: `POST /v1/images/generations`. Đường dẫn gốc: `/api/v3/images/generations`. [Tài liệu chính thức Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Khác biệt cốt lõi giữa các model**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Flagship mới nhất]: Nâng cấp mạnh **độ nhất quán chỉnh sửa nhiều lượt**, **tạo ảnh RGBA nền trong suốt gốc** cho cả văn bản-sang-ảnh và ảnh-sang-ảnh (tối đa 10 ảnh tham chiếu thường, không cần sẵn kênh alpha), **tách lớp chi tiết** (1 nền + tối đa **99** lớp qua `layer_decomposition_options.max_images`) và **OCR văn bản đa định dạng** (`text_recognition: true`). Mặc định: `output_format: "png"`, `background: "auto"`. **Không hỗ trợ bộ ảnh (`n > 1`), tìm kiếm web hay streaming**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Nhanh] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Ảnh đơn, chỉnh sửa tương tác, tách lớp (1 nền + tối đa 16 lớp), nền trong suốt (chỉ 1 ảnh PNG RGBA). Mặc định: `jpeg`, `opaque`. **Không hỗ trợ bộ ảnh, OCR, tìm kiếm web hay streaming**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Bộ ảnh]: Hỗ trợ **tạo bộ ảnh (`n: 2~15`)**, tìm kiếm web (chỉ 5.0 Lite) và streaming; không hỗ trợ tách lớp, RGBA hay OCR.

---

## 1. Ví dụ yêu cầu (POST)

* **Đường dẫn**: `https://{{domain}}/v1/images/generations`
* **Xác thực**: `Authorization: Bearer sk-your_token`

### A. Tạo ảnh đơn (Khuyên dùng Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Chú chó Shiba Inu mặc trang phục lễ hội màu đỏ dưới đèn lồng đỏ, phong cách minh họa ấm áp",
    "size": "2K",
    "watermark": false
  }'
```

### B. Tạo bộ ảnh (Chỉ 5.0 Lite / 4.5)

Truyền `n` (2–15), gateway tự động chuyển sang `sequential_image_generation: "auto"` và `sequential_image_generation_options: {"max_images": n}`. **5.5 / 5.0 Flash / 5.0 Pro không hỗ trợ bộ ảnh**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Truyện tranh 4 khung về chú mèo con khám phá khu rừng phép thuật, minh họa ấm áp",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Ảnh-sang-ảnh / Chỉnh sửa nhất quán nhiều lượt

5.5 / 5.0 Flash / 5.0 Pro nhận 1–10 ảnh tham chiếu (hỗ trợ tọa độ `<bbox>x1 y1 x2 y2</bbox>`); Lite / 4.5 nhận 1–14 ảnh. Với **Seedream 5.5**, nên dùng ảnh RGB kèm `background: "opaque"` để giữ độ ổn định cao nhất qua nhiều lượt chỉnh sửa.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Thêm kính râm tròn cổ điển cho nhân vật, giữ nguyên khuôn mặt, kiểu tóc, trang phục, bối cảnh và bố cục",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Ảnh RGBA nền trong suốt gốc (`background: "transparent"`)

* **Seedream 5.5**: Hỗ trợ cả **văn bản-sang-RGBA** và **ảnh-sang-RGBA** (tối đa 10 ảnh tham chiếu thường, không cần sẵn nền trong suốt).
* **Seedream 5.0 Flash / Pro**: Chỉ 1 ảnh PNG trong suốt đầu vào.
* Khi đặt `background: "transparent"`, bắt buộc `output_format: "png"` (`jpeg` sẽ báo lỗi).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Standee mica trong suốt chủ đề Giáng sinh với viền trắng mảnh, nền trong suốt",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Tách lớp chi tiết & OCR đa định dạng (`layer_decomposition`)

* **Seedream 5.5**: 1 ảnh đầu vào → **1 nền (`z_index=0`) + tối đa 99 lớp PNG trong suốt**. Điều chỉnh số lượng qua `layer_decomposition_options.max_images` (`2–100`, mặc định `30`) và bật `text_recognition: true` để trích xuất OCR cho các lớp chữ tiêu chuẩn.
* **Seedream 5.0 Flash / Pro**: Tối đa 1 nền + 16 lớp; không hỗ trợ `layer_decomposition_options` và OCR.
* Lưu ý: **Không** truyền `background` khi tách lớp (gây lỗi); `output_format` chỉ áp dụng cho nền, các lớp luôn là PNG trong suốt và `size` mặc định là `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Tách tiêu đề chữ, hình minh họa chính và chi tiết trang trí thành các lớp riêng biệt, tự động phục hồi nền",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. Từ điển tham số

| Tham số | Kiểu | Bắt buộc | Mặc định | Mô tả |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Có** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Tùy chọn | - | Mô tả hoặc lệnh chỉnh sửa (có thể bỏ trống khi tách lớp tự động) |
| `image` / `image_urls` | string / array | Không | - | URL hoặc Base64 chữ thường (`data:image/png;base64,...`). 5.5/5.0: 1–10 ảnh (≤30 MB, `[196, 6000×6000]`); tách lớp: 1 ảnh `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | Không | `"2K"` (`"auto"` tách lớp) | Cách 1: `1K`/`1.5K`/`2K` (tách lớp + `auto`; Lite `2K`/`3K`/`4K`). Cách 2 (chỉ tạo ảnh): `RxC` pixel (`[921600, 4624220]`, tỉ lệ `[1/16, 16]`) |
| `n` | integer | Không | `1` | Số lượng ảnh (1–15). `n > 1` chỉ cho 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | Không | `"disabled"` | `"auto"` / `"disabled"` (chỉ Lite / 4.5) |
| `sequential_image_generation_options` | object | Không | - | VD `{"max_images": 4}` (chỉ Lite / 4.5) |
| `layer_decomposition` | boolean | Không | `false` | `true` tách lớp / `false` tạo ảnh thường (5.5: 1+≤99; 5.0 Flash/Pro: 1+≤16) |
| `layer_decomposition_options` | object | Không | - | **Chỉ Seedream 5.5**: `max_images` (`[2, 100]`, mặc định `30`), `text_recognition` (boolean: `true` bật / `false` tắt OCR, mặc định `false`) |
| `background` | string | Không | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Chỉ tạo ảnh**; `transparent` yêu cầu `output_format: "png"` |
| `output_format` | string | Không | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (khi tách lớp chỉ áp dụng cho ảnh nền) |
| `response_format` | string | Không | `"url"` | `url` (hiệu lực 24 giờ) hoặc `b64_json` |
| `watermark` | boolean | Không | `true` | `true` thêm watermark góc dưới phải / `false` không thêm |
| `web_search` | boolean | Không | `false` | `true` bật / `false` tắt tìm kiếm web (**chỉ 5.0 Lite**) |
| `stream` | boolean | Không | `false` | `true` streaming / `false` trả về một lần (chỉ 5.0 Lite / 4.5) |
| `seed` | integer | Không | - | Số nguyên seed ngẫu nhiên (bỏ trống là ngẫu nhiên, cùng giá trị tái lập được) |

---

## 3. Cấu trúc phản hồi & OCR đa định dạng

* **Thường**: `data[].url` (hiệu lực 24 giờ) hoặc `data[].b64_json`.
* **Tách lớp**: Mảng sắp xếp theo `z_index` (`0` = ảnh nền; các phần tử còn lại là PNG trong suốt kèm `bounding_box.absolute` và `normalized` `[0, 1000]`).
* **OCR đa định dạng (chỉ Seedream 5.5)**: Các lớp chữ tiêu chuẩn trả thêm `data[].text_recognition` (`text`, `lines[].bounding_box`, `lines[].runs[]` gồm `text` và `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. So sánh tính năng model

| Tính năng | Seedream 5.5 (Mới) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Ảnh đơn** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Bộ ảnh (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Ảnh tham chiếu** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Văn bản)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Ảnh)** | ✅ (≤10 ảnh thường) | ⚠️ 1 PNG RGBA | ⚠️ 1 PNG RGBA | ❌ | ❌ |
| **Tách lớp** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Giới hạn lớp (`max_images`)** | ✅ (2–100, mặc định 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR đa định dạng** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Tìm kiếm / Stream** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Định dạng / Nền mặc định** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
