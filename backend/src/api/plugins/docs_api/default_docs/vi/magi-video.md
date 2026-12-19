# Tạo video MAGI-2

Mô hình video kèm âm thanh `magi-2` của Sand.ai hỗ trợ **độ phân giải 1080p, thời lượng nguyên 4–30 giây và âm thanh đồng bộ mặc định**, bao gồm văn bản thành video, khung đầu/cuối và tham chiếu đa phương thức (ảnh, video, âm thanh).

* **Tương thích OpenAI**: Tạo `POST /v1/video/generations`, tra cứu `GET /v1/video/generations/{task_id}` (hoặc `/v1/tasks/{task_id}`)
* **Sand.ai Native**: Tạo `POST /v2/generations`, tra cứu `GET /v2/generations/{id}`
* **Sand.ai Ark**: Tạo `POST /compatible/ark/api/v3/contents/generations/tasks`, tra cứu `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (xem **[MAGI-2 Native]({{doc:magi-native}})**)

> [!NOTE]
> * **Mặc định**: Độ phân giải cố định `1080p` (tính theo diện tích điểm ảnh tương đương ≈ `1920×1080`); thời lượng `4`–`30` giây hoặc `-1` tự động (mặc định `5`); `generate_audio` / `generateAudio` mặc định `true`.
> * **Tài nguyên**: Phải dùng URL `https://` công khai (≤ 10 ảnh, ≤ 5 video tổng ≤ 30s, ≤ 5 âm thanh tổng ≤ 30s).
> * **Khung hình vs Đa ảnh**: Truyền 1 ảnh hoặc chỉ định `role: "first_frame"` / `"last_frame"` trong `images` để điều khiển khung; ≥ 2 URL thuần (hoặc `role: "reference_image"`) là tham chiếu đa ảnh.
> * **Không gửi `watermark`**: Giao thức gốc từ chối `watermark`; kết quả trả về URL trực tiếp không cần xác thực.

---

## 1. Tạo tác vụ (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Header xác thực**: `Authorization: Bearer sk-your_token_here`

### A. Văn bản thành video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Phố Tokyo cyberpunk trong đêm mưa, ánh đèn neon phản chiếu trên mặt đường ướt, máy quay tiến chậm kèm tiếng mưa và xe cộ xa xa",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Khung đầu / cuối
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Chuyển cảnh mượt mà từ đỉnh núi tuyết bình minh sang biển mây hoàng hôn rực rỡ, máy quay nâng chậm cùng tiếng gió nhẹ",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Tham chiếu đa phương thức
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Giữ nguyên ngoại hình nhân vật từ ảnh tham chiếu và chuyển động máy quay từ video tham chiếu, dạo bước trên cầu gỗ ven biển cùng giai điệu nền",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Tra cứu kết quả (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Bảng tham số

| Tương thích OpenAI | Sand.ai gốc (`/v2/generations`) | Ark tương thích (`/compatible/ark/...`) | Kiểu | Bắt buộc | Mặc định | Mô tả & giới hạn |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Có** | - | ID mô hình, ví dụ `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | ĐK | - | Mô tả cảnh và chuyển động (tối đa 15.000 ký tự; bắt buộc cho văn bản thành video, tùy chọn trên Ark gốc khi có ảnh/media nhưng một số kênh trung chuyển vẫn yêu cầu). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Không | - | URL ảnh hoặc mảng `{url, role}` (tối đa 10 ảnh; 1 ảnh = khung đầu, hỗ trợ `first_frame` / `last_frame` / `reference_image`, ≥ 2 URL thuần = tham chiếu đa ảnh). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Không | - | URL video tham chiếu (tối đa 5 đoạn; 2–30s/đoạn, tổng ≤ 30s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Không | - | URL âm thanh tham chiếu (tối đa 5 đoạn; tổng ≤ 30s). |
| `duration` | `duration` | `duration` | `integer` | Không | `5` | Thời lượng video theo giây (số nguyên `4`–`30` hoặc `-1` tự chọn). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Không | `"16:9"` | Tỷ lệ khung hình: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` hoặc `"adaptive"` (gốc hỗ trợ thêm `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | Không | `"1080p"` | Độ phân giải (chỉ hỗ trợ `"1080p"`; quy đổi theo diện tích tương đương, ví dụ `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Không | `true` | `true` tạo âm thanh / `false` tắt tiếng. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Không | `false` | `true` bật / `false` tắt tối ưu hóa prompt. |
| `seed` | `seed` | `seed` | `integer` | Không | `-1` | Hạt giống ngẫu nhiên (`-1` ngẫu nhiên hoặc `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Không | - | Chế độ tham chiếu đa phương thức (tùy chọn trên Ark, ví dụ `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Không | - | Mã định danh an toàn người dùng cuối (1–64 ký tự ASCII in được không khoảng trắng, trả nguyên văn khi tra cứu). |

---

## 4. Ví dụ phản hồi

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
