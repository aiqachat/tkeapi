# การสร้างรูปภาพ Qwen

รองรับมาตรฐาน OpenAI: `POST /v1/images/generations` พาธแบบเนทีฟ: `/api/v1/services/aigc/multimodal-generation/generation` [API การสร้างรูปภาพ](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> โปรดยึด Model ID ตาม "รายการโมเดลที่เปิดให้บริการ" บนแพลตฟอร์ม สำหรับพาธแบบรองรับ OpenAI ให้ใช้ **`prompt` + `image` / `image_urls`**; ไม่รองรับ `messages`, `style` และ `quality`

---

## 1. การเชื่อมต่อแบบรองรับ OpenAI (POST)

* **พาธ**: `https://{{domain}}/v1/images/generations`
* **การยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างภาพจากข้อความ (Text-to-Image)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "ทิวทัศน์เมืองไซเบอร์พังก์ยามค่ำคืน แสงสะท้อนนีออน สมจริงคมชัดระดับอัลตราเอชดี องค์ประกอบภาพระดับภาพยนตร์",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. อ้างอิงภาพเดียว / Image-to-Image

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "ตัวละครจากภาพอ้างอิงยืนมองออกไปไกลข้างหน้าต่างห้องสมุด แสงธรรมชาติสไตล์ภาพยนตร์",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. การสร้างภาพจากภาพอ้างอิงหลายภาพ

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "ใช้รูปลักษณ์ตัวละครจากภาพที่ 1 และบรรยากาศฉากจากภาพที่ 2 สไตล์ภาพประกอบเป็นหนึ่งเดียวกัน แสงธรรมชาติโทนอุ่น",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Negative Prompt

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "ทิวทัศน์เมืองไซเบอร์พังก์ยามค่ำคืน แสงสะท้อนนีออน สมจริงคมชัดระดับอัลตราเอชดี",
    "negative_prompt": "เบลอ, คุณภาพต่ำ, ผิดรูป, ลายน้ำ",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. พจนานุกรมพารามิเตอร์แบบรองรับ OpenAI

| พารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :---: | :--- |
| `model` | `string` | ใช่ | เช่น `qwen-image-3.0-pro` |
| `prompt` | `string` | ใช่ | คำอธิบายภาพ |
| `negative_prompt` | `string` | ไม่ | Negative prompt |
| `image` | `string / array` | ไม่ | URL ภาพอ้างอิง: สตริงเดี่ยวหรืออาร์เรย์ URL |
| `image_urls` | `array` | ไม่ | อาร์เรย์ URL อ้างอิงหลายภาพ (เทียบเท่ากับอาร์เรย์ `image` เลือกใช้อย่างใดอย่างหนึ่ง) |
| `size` | `string` | ไม่ | เช่น `1024*1024`, `1280*720`; รูปแบบ `1024x1024` จะถูกแปลงเป็น `*` โดยอัตโนมัติ |
| `n` | `integer` | ไม่ | จำนวนภาพที่สร้าง ค่าเริ่มต้น `1` |
| `response_format` | `string` | ไม่ | `url` (ค่าเริ่มต้น, ลิงก์ภาพ) หรือ `b64_json` (เข้ารหัส Base64) |

---

## 3. เส้นทางเนทีฟของ Alibaba Bailian (โดยสังเขป)

| ความสามารถ | เส้นทาง |
| :--- | :--- |
| ส่งคำขอสร้างภาพ | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| ตรวจสอบงานอะซิงโครนัส | `GET /api/v1/tasks/{task_id}` |

Payload ที่มีโครงสร้าง `input` / `parameters` ทางการอยู่แล้วจะถูกส่งต่อโดยตรงโดยไม่ดัดแปลง งานแบบอะซิงโครนัสต้องระบุ Header `X-DashScope-Async: enable`

---

## 4. ตัวอย่างการตอบกลับ (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
