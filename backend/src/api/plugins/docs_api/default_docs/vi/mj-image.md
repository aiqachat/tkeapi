# Tạo ảnh Midjourney

Tương thích OpenAI: `POST /v1/images/generations`. [Tài liệu tham số chính thức Midjourney](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **Lưu ý bắt buộc trước khi tích hợp**:
> * **Thay thế tên mô hình**: Các tên `MJ-v7`, `MJ-v8.1`, `MJ-v8.2` trong tài liệu **chỉ là tên ví dụ**; khi gọi thực tế vui lòng thay bằng Model ID thật tương ứng trong "Chợ Mô hình / Danh sách Mô hình Khả dụng" của nền tảng.
> * **Cố định tạo 4 ảnh**: Mỗi yêu cầu luôn tạo và trả về **4** URL ảnh ứng viên dạng lưới 2×2 (mảng `data`); không hỗ trợ tùy chỉnh số lượng ảnh mỗi lần gọi.
> * **Tham số định nghĩa trong Prompt**: Không hỗ trợ chỉ định trực tiếp độ phân giải pixel tùy ý; tỷ lệ khung hình (`--ar`), chất lượng (`--q`), tham chiếu phong cách/chủ thể (`--sref` / `--oref`), v.v. đều được điều khiển qua các cờ hậu tố ở cuối văn bản `prompt`.

---

## 1. Ví dụ gọi tạo ảnh (POST)

* **Đường dẫn yêu cầu**: `https://{{domain}}/v1/images/generations`
* **Header yêu cầu**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Tạo ảnh từ văn bản
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Tạo ảnh từ ảnh (Tham chiếu một ảnh)
Hỗ trợ 1 ảnh tham chiếu cơ sở mỗi lần gọi (JPEG/PNG/WEBP, ≤10MB), truyền qua trường `image` và điều chỉnh trọng số ảnh tham chiếu bằng `--iw 0-3` (mặc định `1`):
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Prompt mẫu --ar 16:9 --iw 1.5"
}
```

### ③ Tham chiếu nhiều ảnh (Chủ thể / Bố cục / Màu sắc)
Đặt trực tiếp nhiều URL ảnh ở đầu `prompt` (cách nhau bằng dấu cách), kết hợp với `--iw` để kiểm soát mức độ ảnh hưởng của ảnh tham chiếu lên kết quả:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Hai người đang khiêu vũ --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Nhiều ảnh tham chiếu phong cách (`--sref`)
Phù hợp để kế thừa phong cách tổng thể (bảng màu, nét vẽ, cảm giác ống kính, chất liệu, v.v.) từ nhiều ảnh. Các URL cách nhau bằng dấu cách, dùng `--sw` (`0`–`1000`, mặc định `100`) để điều chỉnh cường độ tham chiếu phong cách:
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Tham chiếu đồng nhất nhân vật / vật thể (`--oref`, chỉ `MJ-v7`)
Phù hợp để duy trì tính nhất quán cho nhân vật, nhân vật IP, vật thể, phương tiện, v.v. `--oref` chỉ hỗ trợ **1** URL ảnh tham chiếu, kết hợp với `--ow` (`1`–`1000`, mặc định `100`) để điều chỉnh mức độ bám sát. Chỉ hỗ trợ trên `MJ-v7`; `MJ-v8.1` và `MJ-v8.2` không hỗ trợ `--cref` và `--oref` (và trên `MJ-v7`, `--oref` không tương thích `--q 4`):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Kết hợp ảnh tham chiếu nội dung + ảnh tham chiếu phong cách
URL ảnh ở đầu `prompt` đóng vai trò là **tham chiếu nội dung/chủ thể** (điều chỉnh trọng số bằng `--iw`), còn URL ảnh sau `--sref` đóng vai trò là **tham chiếu phong cách** (điều chỉnh trọng số bằng `--sw`):
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Kết hợp tham chiếu vạn vật + ảnh tham chiếu phong cách (`--oref` + `--sref`, chỉ `MJ-v7`)
Phù hợp cho việc tạo đồng nhất nhân vật phim ngắn, người ảo, nhân vật anime, đại sứ thương hiệu, v.v.; có thể kết hợp `--oref` (1 ảnh tham chiếu chủ thể/nhân vật + `--ow`) với `--sref` (nhiều ảnh tham chiếu phong cách + `--sw`) (chỉ `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Mô tả tham số và khả năng

### 2.1 Các trường trong Request Body
| Tham số | Kiểu | Bắt buộc | Mô tả |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Có** | Model ID trên nền tảng (ví dụ `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`; kiểm tra danh sách mô hình thực tế trên nền tảng) |
| `prompt` | `string` | **Có** | Văn bản mô tả kèm hậu tố tham số chính thức (ví dụ `--ar 16:9 --q 2`) |
| `image` | `string / array` | Không | URL hoặc Base64 của ảnh tham chiếu đơn (với tham chiếu nhiều ảnh, `--sref`, `--oref` (chỉ `MJ-v7`), vui lòng ghi URL trực tiếp vào `prompt`) |

### 2.2 Tỷ lệ khung hình chuẩn (`--ar`) và quy tắc độ phân giải
Điều khiển tỷ lệ khung hình qua `--ar W:H` (tỷ lệ số nguyên tối giản; không hỗ trợ tỷ lệ số thập phân không chuẩn và sẽ tự động xấp xỉ; độ phân giải gốc tối đa khoảng 1,04 triệu điểm ảnh):
* `1:1` (hình vuông mặc định, ảnh đại diện/biểu tượng): `1024×1024` (`2048×2048` sau khi phóng to)
* `16:9` (hình nền ngang/video): `1456×816` / `1024×576` (`2048×1152` sau khi phóng to)
* `9:16` (màn hình dọc điện thoại/bài đăng dọc): `816×1456` / `576×1024` (`1152×2048` sau khi phóng to)
* `3:2` (nhiếp ảnh ngang): `1344×896` / `1024×682` (`2048×1364` sau khi phóng to)
* `2:3` (áp phích dọc): `682×1024` (`1364×2048` sau khi phóng to)
* `4:3`: `1232×928`; `4:5` (dọc tiêu chuẩn): `819×1024` (`1638×2048` sau khi phóng to); `21:9` (siêu rộng): `1024×432` (`2048×864` sau khi phóng to)

### 2.3 Ma trận hỗ trợ phiên bản tham số Prompt
| Tham số | Mô tả | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Tỷ lệ khung hình (ví dụ `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Mức chất lượng kết xuất | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Chế độ thô, giảm làm đẹp mặc định của MJ | ✅ | ✅ | ✅ |
| `--hd` | Kết xuất HD 2K gốc | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Độ ngẫu nhiên và đa dạng kết quả (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Hạt giống ngẫu nhiên để tái tạo ảnh | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Cường độ phong cách hóa (`0`–`1000`, mặc định `250`) | ✅ | ✅ | ✅ |
| `--iw` | Trọng số ảnh tham chiếu (mặc định `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Loại trừ yếu tố | ✅ | ✅ | ✅ |
| `--sref` | Ảnh tham chiếu phong cách (kết hợp `--sw 0-1000`, mặc định `100`) | ✅ | ✅ | ✅ |
| `--oref` | Tham chiếu vạn vật (nhất quán vật thể / nhân vật; kèm `--ow 1-1000`, mặc định `100`, chỉ 1 ảnh, chỉ `MJ-v7`) | ✅ | ❌ | ❌ |
| `--cref` | Tham chiếu nhân vật (đã ngừng dùng, chỉ V6/Niji 6; trên V7 dùng `--oref`, trên V8.1/V8.2 thay bằng Edit Model) | ❌ | ❌ | ❌ |
| `--stop` | Dừng kết xuất giữa chừng | ✅ | ❌ | ❌ |
| `--tile` | Họa tiết lặp liền mạch | ✅ | ✅ | ✅ |
| `--exp` | Tăng cường sắc độ động | ✅ | ✅ | ✅ |
| `--weird` | Độ kỳ dị siêu thực (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Chế độ bản nháp | ✅ | ✅ (quy tắc khác) | ✅ |
| `::` | Trọng số phân đoạn đa prompt | ✅ | ❌ | ❌ |

---

## 3. Ví dụ kết quả trả về (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
