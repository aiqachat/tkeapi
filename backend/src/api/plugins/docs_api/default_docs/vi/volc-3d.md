# Tạo 3D Volcengine

Tương thích OpenAI: `POST /v1/3d/generations`; đường dẫn gốc: `POST /api/v3/contents/generations/tasks`. [API Tạo 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Tổng quan khả năng

| Tiêu chí | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Văn bản sang 3D** | ✗ (chỉ 1 ảnh) | ✓ (chỉ Prompt tiếng Anh) | ✗ (cần ảnh tham chiếu) |
| **Ảnh đơn sang 3D** | ✓ | ✓ | ✓ |
| **Đa ảnh / Đa góc nhìn sang 3D** | ✗ | ✓ | ✓ |
| **Định dạng tệp đầu ra** | `glb` (mặc định) / `obj` / `usd` / `usdz` | `glb` (mặc định) / `obj` / `fbx` / `usdz`, v.v. | `1=obj` (mặc định) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Cách tính phí** | `usage.completion_tokens` (hoàn tiền nếu lỗi/hủy hàng đợi) | Như bên trái | Như bên trái |

## Kịch bản sử dụng & ví dụ yêu cầu

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Ảnh đơn sang 3D (`doubao-seed3d-2-0-260328`)
> **Lưu ý**: Chỉ hỗ trợ một ảnh đầu vào; không hỗ trợ văn bản thuần túy hoặc nhiều ảnh.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Văn bản / Ảnh sang 3D (`hyper3d-gen2-260112`)
> **Lưu ý**: Chỉ hỗ trợ Prompt tiếng Anh; có thể thêm một hoặc nhiều `images` và truyền trực tiếp các trường ở tầng gốc qua điểm cuối OpenAI.

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D Đa góc nhìn sang 3D (`hitem3d-2-0-251223`)
> **Lưu ý**: Hỗ trợ 1 ảnh và đa góc nhìn; truyền trực tiếp ở tầng gốc trên điểm cuối OpenAI, chuỗi định dạng như `"glb"` tự chuyển sang mã nguyên `1..5`.

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. Chuyển tiếp giao thức gốc Volcengine (`/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **Truy vấn**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Hủy**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Danh sách**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Truy vấn & ví dụ phản hồi

### Phản hồi chuẩn OpenAI (`GET /v1/3d/generations/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### Phản hồi gốc Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> Liên kết tệp trả về có thời hạn hiệu lực, vui lòng tải xuống kịp thời (bật lưu trữ đối tượng sẽ tự thay bằng URL vĩnh viễn).

## Từ điển tham số đầy đủ

| Tham số | Kiểu | Áp dụng | Mô tả |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Chung | Bắt buộc, ID mô hình (hỗ trợ bí danh và điểm cuối Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Văn bản mô tả tiếng Anh |
| `images` / `image_urls` | `array` | Chung | URL ảnh hoặc Base64 (Seed3D tối đa 1 ảnh, Hyper3D/Hitem3D hỗ trợ nhiều ảnh) |
| `file_format` | `string \| integer` | Chung | Seed3D: `glb`(mặc định)/`obj`/`usd`/`usdz`; Hyper3D: `glb`(mặc định), v.v. (nhận `fileformat`/`ff`); Hitem3D: `1=obj`(mặc định)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (chuỗi tự chuyển mã) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Mức chi tiết: `low` / `medium`(mặc định) / `high` (Hyper3D nhận `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Hạt giống ngẫu nhiên |
| `material` | `string` | Hyper3D | Loại vật liệu, mặc định `"PBR"` (`Shaded` / `All`, v.v.) |
| `mesh_mode` | `string` | Hyper3D | Dạng lưới, mặc định `"Quad"` (`Raw`, v.v.) |
| `quality_override` | `number` | Hyper3D | Giới hạn số mặt đa giác tùy chỉnh |
| `addons` | `string` | Hyper3D | Tùy chọn tăng cường kết cấu, như `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Giữ kênh trong suốt Alpha, mặc định `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Ràng buộc khung bao, ví dụ `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Tư thế chuẩn A/T-Pose, mặc định `false` |
| `hd_texture` | `boolean` | Hyper3D | Kết cấu độ phân giải cao (HD), mặc định `false` |
| `resolution` | `string` | Hitem3D | Độ phân giải, mặc định `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Số mặt mục tiêu, ví dụ `2000000` |
| `request_type` | `integer` | Hitem3D | Loại yêu cầu tạo, mặc định `3` |
| `multi_images_bit` | `string` | Hitem3D | Mặt nạ bit hướng đa góc nhìn |
| `callback_url` | `string` | Chung | Địa chỉ webhook khi hoàn tất (bắt buộc HTTPS công khai) |
| `content` | `array` | Gốc | Mảng đa phương thức gốc `/api/v3/contents/generations/tasks` |

> Với điểm cuối OpenAI hãy truyền trực tiếp các tham số ở tầng gốc; với điểm cuối gốc vui lòng ghi tùy chọn điều khiển Hyper3D / Hitem3D vào `content.text` theo định dạng `--<cờ> <giá_trị>`.
