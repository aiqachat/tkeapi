# การสร้างภาพ Kling

เข้ากันได้กับ OpenAI: `POST /v1/images/generations` เส้นทางแบบดั้งเดิม: `/v1/images/generations`, `/v1/images/omni-image`

---

## 1. ตัวอย่างโค้ดส่งงานสร้างภาพ (POST)

* **HTTP Method**: `POST`
* **เส้นทางคำขอ**: `https://{{domain}}/v1/images/generations`
* **ส่วนหัวคำขอยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างภาพจากข้อความแบบคลาสสิก (พร้อมควบคุมอัตราส่วนและพรอมต์เชิงลบ)

คุณสามารถควบคุมผลลัพธ์การสร้างภาพได้โดยกำหนดอัตราส่วน ความละเอียด และพรอมต์เชิงลบ

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "ถนนในเมืองใหญ่ที่คึกคักในคืนฝนตก แสงไฟนีออนสะท้อนบนพื้นถนนที่เปียกลื่น สไตล์ไซไฟสมจริง การจัดแสงน้อยระดับภาพยนตร์ ความละเอียด 4K",
    "negative_prompt": "คุณภาพต่ำ, เบลอ, สัดส่วนผิดเพี้ยน, บิดเบี้ยว, น่าเกลียด",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. สร้างภาพจากภาพและการอ้างอิงหลายภาพของตัวแบบ (Image-to-Image / Subject Image)

ส่ง `image` / `image_urls` เพื่อทำ Image-to-Image หรือการอ้างอิงตัวแบบ (1 ภาพสำหรับ Image-to-Image, หลายภาพสำหรับการอ้างอิงตัวแบบ)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "วาดดีไซน์ตัวละครการ์ตูนจากภาพที่ 1 ใหม่และผสานเข้ากับพื้นหลัง โดยคงท่าทางไว้เหมือนเดิม",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. พจนานุกรมพารามิเตอร์ฉบับสมบูรณ์

| พารามิเตอร์ | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **ใช่** | - | โมเดลสร้างภาพ เช่น `kling-v3-omni` |
| `prompt` | `string` | **ใช่** | - | พรอมต์อธิบายภาพ สูงสุด 2,000 ตัวอักษร |
| `negative_prompt` | `string` | ไม่ | - | พรอมต์เชิงลบ |
| `ratio` / `aspect_ratio` | `string` | ไม่ | `"1:1"` | สัดส่วนภาพ ตัวเลือก: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"` |
| `resolution` / `size` | `string` | ไม่ | `"1k"` | ระดับความคมชัด: `"1k"` / `"2k"` |
| `image` | `string / array` | ไม่ | - | URL ภาพอ้างอิง (สตริงหรืออาร์เรย์) |
| `image_urls` | `array` | ไม่ | - | อาร์เรย์ URL ภาพอ้างอิง |
| `n` | `integer` | ไม่ | `1` | จำนวนภาพที่สร้าง โดยทั่วไป `1`–`4` |
| `watermark` | `boolean` | ไม่ | `false` | `true` เพิ่มลายน้ำ / `false` ไม่เพิ่ม |
| `response_format` | `string` | ไม่ | `"url"` | `"url"` หรือ `"b64_json"` |

---

## 3. ตัวอย่างผลลัพธ์ที่ส่งคืน (200 OK)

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
