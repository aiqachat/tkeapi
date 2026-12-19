# Hướng dẫn Giao thức Gốc Chính thức Vidu

Nếu ứng dụng client của bạn đã dùng SDK chính thức hoặc payload yêu cầu gốc của Vidu, bạn có thể trỏ trực tiếp Base URL sang nền tảng này và dùng đường dẫn cùng các trường gốc chính thức của Vidu một cách liền mạch. [Trung tâm Tài liệu Nhà phát triển Vidu](https://platform.vidu.cn/docs)

### 1. Giao diện Mô hình Video (Chính thức Gốc)
* **Tạo video từ văn bản (Text-to-Video)**: `POST /ent/v2/text2video` (cần chọn mô hình hỗ trợ tạo từ văn bản, như `viduq2`)
* **Tạo video từ ảnh (Image-to-Video)**: `POST /ent/v2/img2video` (hỗ trợ bởi `viduq4-preview`, `viduq2`, v.v.)
* **Tạo video từ khung đầu & cuối (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (cần chọn mô hình hỗ trợ khung đầu-cuối, như `viduq2`)
* **Tạo video từ tham chiếu (Reference-to-Video)**: `POST /ent/v2/reference2video` (hỗ trợ bởi các mô hình tham chiếu đa chủ thể/âm thanh như `viduq4-preview`)
* **Truy vấn trạng thái tác vụ & lấy kết quả**: `GET /ent/v2/tasks/{id}/creations`

### 2. Xác thực & Thông số chung
* **Phương thức xác thực**: Luôn truyền Bearer token trong HTTP header:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Phản hồi tạo tác vụ**: Chứa mã tác vụ `task_id`, loại tác vụ `type`, trạng thái `state: "created"`, tên mô hình `model` và các tham số đã gửi;
* **Phản hồi truy vấn thăm dò**: Chứa khóa chính tác vụ `id`, loại tác vụ `type`, trạng thái tác vụ `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), mã lỗi `err_code` và danh sách kết quả tạo `creations` (gồm `id`, `url`, `cover_url` của từng video được tạo).

### 3. Ví dụ gọi nguyên bản (Curl)

#### A. Gửi tác vụ tạo video từ ảnh (lấy ví dụ viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Cô gái trong hình quay đầu mỉm cười, làn gió nhẹ thổi bay mái tóc, chuyển động chân thực sống động",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Gửi tác vụ tạo video từ văn bản (Cần dùng mô hình hỗ trợ văn bản)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Trên đồng cỏ xanh rì lộng gió, một chú chó Shiba Inu nhỏ dễ thương vui vẻ chạy nhảy, nắng chan hòa, chất lượng siêu nét",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Truy vấn trạng thái tác vụ
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Lưu ý tương thích
* Nếu bạn dùng ứng dụng chuẩn phổ thông hoặc OpenAI SDK, có thể tiếp tục dùng `/v1/video/generations`;
* Nếu bạn đã tích hợp Vidu official SDK hoặc script định dạng chính thức, hãy gọi trực tiếp `/ent/v2/*`;
* Cả hai cổng giao thức dùng chung một hệ thống phân quyền khóa, kênh cân bằng tải và thanh toán tính phí.
