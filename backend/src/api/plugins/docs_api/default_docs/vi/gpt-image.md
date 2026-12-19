# Tạo ảnh GPT

Các ví dụ gọi API trong hướng dẫn này tuân thủ **đặc tả chính thức OpenAI Images**. Giao diện và tham số **tương thích hoàn toàn 100%** với đặc tả chính thức của OpenAI; bạn có thể gọi trực tiếp bằng SDK chính thức của OpenAI (như thư viện `openai` trên Python / Node.js) hoặc tham số gốc, hoặc tận dụng các tính năng mở rộng của nền tảng (như truyền trực tiếp URL ảnh mạng, mảng tham chiếu nhiều ảnh, v.v.) để tích hợp nhanh mà không cần thay đổi logic nghiệp vụ hiện có.

Tài liệu chính thức tham khảo: [API Tạo ảnh (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [API Chỉnh sửa ảnh (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Địa chỉ gọi cơ bản (Endpoint)

* **Tạo ảnh từ văn bản (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **Chỉnh sửa ảnh và vẽ lại (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **Phương thức xác thực**: `Authorization: Bearer sk-your_token`
* **Định dạng yêu cầu**: `application/json` (khuyến nghị, hỗ trợ truyền thẳng URL ảnh mạng) hoặc `multipart/form-data` (tải lên tệp nhị phân chính thức)

---

## 2. Đề xuất các mô hình phổ biến (Models)

| ID Mô hình | Đặc điểm & Định vị | Tình huống đề xuất |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Mô hình chủ lực khuyến nghị**. Tốc độ nhanh nhất, chi phí tối ưu nhất, chất lượng ảnh mịn nét và tuân thủ câu lệnh cực kỳ xuất sắc | Lựa chọn mặc định cho môi trường sản xuất, phù hợp tạo ảnh tần suất cao, minh họa hàng ngày và ứng dụng tương tác |
| `gpt-image-2.5-sunburst` | **Mô hình cao cấp hàng đầu**. Năng lực tính toán siêu lớn, độ chi tiết tinh xảo và bố cục cảnh phức tạp đạt đỉnh cao | Thiết kế hình ảnh thương mại, in áp phích khổ lớn, bối cảnh phức tạp và các tác vụ đòi hỏi khắt khe về chất liệu vi mô |
| `gpt-image-2` | Mô hình nền tảng thế hệ trước với khả năng tương thích ngược tốt | Tương thích các quy trình làm việc cũ và hệ thống nghiệp vụ hiện hữu |

---

## 3. Bảng tra cứu nhanh tiêu chuẩn độ phân giải (Size & Aspect Ratio)

Giao diện hỗ trợ tỷ lệ chuẩn chính thức và kích thước tùy chỉnh; lập trình viên có thể sử dụng trực tiếp các độ phân giải tiêu chuẩn bên dưới (không cần tự tính bội số):

| Loại tỷ lệ | Tỷ lệ khung hình | 1K Tiêu chuẩn (Mặc định khuyến nghị) | 2K HD | 4K Ultra-HD (Chất lượng đỉnh cao) | Tình huống ứng dụng điển hình |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Ảnh vuông** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Ảnh đại diện, ảnh chính sản phẩm, thiết kế ảnh vuông |
| **Khổ ngang / Video** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Hình nền máy tính, ảnh bìa video ngang, bản trình chiếu |
| **Khổ dọc điện thoại / Áp phích** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Hình nền điện thoại, ảnh bìa video ngắn, áp phích dọc |
| **Khổ ngang truyền thống** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Hiển thị trên máy tính bảng, màn hình truyền thống |
| **Khổ dọc truyền thống** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Trang chi tiết thương mại điện tử, ảnh bài đăng mạng xã hội |
| **Khổ ngang máy ảnh DSLR** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | Nhiếp ảnh chuyên nghiệp, bố cục dàn trang tạp chí |
| **Khổ dọc máy ảnh DSLR** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Nhiếp ảnh chân dung, bìa sách |
| **Siêu rộng điện ảnh** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Khung hình màn ảnh rộng điện ảnh, hình nền màn hình siêu rộng |
| **Bố cục thích ứng** | `auto` | Mô hình tự động suy luận kích thước tối ưu dựa trên ngữ nghĩa prompt | - | Sáng tạo tự do đa dụng |

> [!TIP]
> **Quy tắc độ phân giải tùy chỉnh bất kỳ**: Hỗ trợ truyền `WIDTHxHEIGHT` bất kỳ (ví dụ: `1536x864`), cần đáp ứng:
> 1. **Bội số của 16**: Cả chiều rộng và chiều cao đều phải là bội số nguyên của 16;
> 2. **Giới hạn tỷ lệ khung hình**: Tỷ lệ cạnh dài/ngắn nằm trong khoảng từ `1:3` đến `3:1` (tức `0.33 <= W/H <= 3.0`);
> 3. **Khoảng tổng số pixel**: Tổng số pixel cần nằm trong `[655,360, 8,294,400]`, cạnh đơn tối đa hỗ trợ `3840` (cấp độ 4K vượt `2560x1440` sẽ tốn thời gian tính toán lâu hơn một chút).

---

## 4. Giải thích tham số yêu cầu cốt lõi

| Tên tham số | Kiểu | Bắt buộc | Mặc định | Mô tả chức năng chi tiết & Gợi ý giá trị |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Có** | - | Tên mô hình, khuyến nghị `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (phiên bản cũ là `gpt-image-2`) |
| `prompt` | `string` | **Có** | - | Mô tả nội dung hình ảnh, phong cách nghệ thuật, bố cục và chi tiết môi trường (tối đa khoảng 32.000 ký tự) |
| `size` | `string` | Không | `auto` | Độ phân giải đầu ra, có thể truyền giá trị đặt sẵn ở bảng trên (như `1024x1024`, `3840x2160`) hoặc kích thước tùy chỉnh hợp lệ |
| `quality` | `string` | Không | `auto` | **Cấp độ chất lượng ảnh**:<br>• `auto`: Tự thích ứng thông minh (mặc định);<br>• `low`: Tiêu hao thấp, cực nhanh, dùng cho phác thảo ý tưởng và kiểm chứng tốc độ cao;<br>• `medium`: Cân bằng cho tương tác hàng ngày;<br>• `high`: Mức khuyến nghị cho sản xuất, chi tiết phong phú tự nhiên;<br>• `xhigh` / `max`: **Chất lượng đỉnh cao độc quyền trên GPT-Image-2.5**, ánh sáng cận cảnh, sợi tóc vi mô và chất liệu phức tạp chân thực tối đa, phù hợp in ấn thương mại. |
| `background` | `string` | Không | `auto` | **Kiểm soát độ trong suốt nền**:<br>• `auto`: Tự động nhận diện (mặc định);<br>• `transparent`: **Tạo ảnh nền trong suốt** (không cần tách nền), **bắt buộc đi kèm `output_format="png"` hoặc `"webp"`**;<br>• `opaque`: Bắt buộc tạo bối cảnh nền đặc. |
| `output_format` | `string` | Không | `png` | **Định dạng mã hóa ảnh**: `png` (không mất dữ liệu/hỗ trợ trong suốt), `webp` (nén cao hiện đại/hỗ trợ trong suốt), `jpeg` (nén có mất dữ liệu tiêu chuẩn/không hỗ trợ trong suốt) |
| `output_compression` | `integer` | Không | `100` | **Tỷ lệ nén ảnh**: `0` ~ `100`, chỉ có hiệu lực với `webp` hoặc `jpeg`, giá trị càng nhỏ dung lượng tệp càng nhẹ |
| `moderation` | `string` | Không | `auto` | **Chính sách kiểm duyệt an toàn nội dung**: `auto` (bộ lọc an toàn chuẩn chính thức) hoặc `low` (nới lỏng bộ lọc để giảm chặn nhầm đối với sáng tác nghệ thuật đặc thù hoặc giải phẫu y học) |
| `n` | `integer` | Không | `1` | Số lượng ảnh tạo ra trong một lần gọi (`1` ~ `10`) |
| `response_format` | `string` | Không | `url` | **Định dạng trả về**: `url` (liên kết ảnh lưu trữ trên Gateway) hoặc `b64_json` (dữ liệu mã hóa Base64). Gateway sẽ tự động thích ứng khi chuyển tiếp tới upstream và trả về URL ảnh hoặc Base64 theo tham số này |
| `image` | `file / string / array` | Không | - | **Chỉ dùng cho `/v1/images/edits`**: Ảnh gốc để chỉnh sửa và ảnh tham chiếu. **Hỗ trợ một hoặc nhiều ảnh** (tối đa 16 ảnh):<br>• **Một ảnh**: Truyền chuỗi URL một ảnh hoặc một tệp Form-Data;<br>• **Nhiều ảnh**: Truyền mảng URL ảnh (như `["https://...", "https://..."]`) hoặc chỉ định nhiều lần `-F "image=@file1" -F "image=@file2"`;<br>• Bí danh tương thích: Đồng thời hỗ trợ mảng `images` hoặc `image_urls`. |
| `mask` | `file / string` | Không | - | **Chỉ dùng cho `/v1/images/edits`**: Mặt nạ chỉnh sửa. Phải là ảnh PNG có kênh Alpha trong suốt; vùng trong suốt (Alpha=0) chính là vùng mục tiêu vẽ lại cục bộ |

---

## 5. Thực chiến các tình huống Tạo ảnh từ văn bản (Text-to-Image)

### A. Tích hợp nhanh phổ biến (Gọi tối giản)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Một phi hành gia theo phong cách tối giản đứng trên bề mặt đỏ của sao Hỏa, nền là bầu trời sao bao la hùng vĩ và dải ngân hà",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Tạo hình nền siêu nét 4K (16:9 + Chất lượng đỉnh cao max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Siêu đô thị cyberpunk tương lai trong đêm mưa, con phố ướt át phản chiếu ánh đèn neon, phi thuyền bay lượn giữa các tòa nhà chọc trời, độ phân giải siêu cao cực kỳ chi tiết",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Ảnh nền trong suốt hoàn toàn không cần tách nền (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Một biểu tượng thư mục bằng kính 3D nổi khối, thiết kế hiện đại tối giản, viền sắc nét, nền trong suốt hoàn toàn, không bóng đổ không tạp chất",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Toàn bộ tính năng Chỉnh sửa ảnh và Vẽ lại cục bộ (Image Edits)

Hỗ trợ truyền thẳng URL ảnh mạng bằng JSON (không cần tải tệp) và tải lên tệp qua Form-Data chính thức.

### A. Chỉnh sửa một / nhiều ảnh qua JSON (Truyền trực tiếp URL ảnh, tối đa 16 ảnh)

Với một ảnh, truyền chuỗi một URL; với nhiều ảnh, truyền mảng URL để hòa trộn nhiều ảnh và chuyển đổi phong cách:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Giữ nguyên đặc điểm và khuôn mặt của nhân vật chính, hòa nhập nhân vật vào phong cách và trang phục cyberpunk tương lai của bức ảnh thứ hai",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Vẽ lại vùng tô mặt nạ cục bộ (Mask Inpainting)

Chỉ định ảnh mặt nạ trong suốt qua `mask`; phần kênh trong suốt (Alpha=0) chính là vùng sẽ được vẽ lại và thay thế:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Thêm một cặp kính râm phi công phản quang cực ngầu vào vùng khuôn mặt được tô mặt nạ, giữ ánh sáng và bóng đổ chân thực",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Form-Data chính thức (Tải lên trực tiếp tệp nhị phân cục bộ)

Hỗ trợ truyền thẳng một tệp `-F "image=@file.png"` hoặc nhiều tệp `-F "image=@file1.png" -F "image=@file2.png"`:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Thêm một cặp kính râm cực ngầu vào vùng được tô mặt nạ, giữ ánh sáng và bóng đổ chân thực" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Ví dụ phản hồi (200 OK)

### Định dạng trả về URL mặc định:
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Định dạng trả về Base64 (Khi yêu cầu truyền `"response_format": "b64_json"`):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
