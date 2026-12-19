# การสร้างภาพ Gemini

เข้ากันได้กับ OpenAI: `POST /v1/images/generations` เส้นทางแบบดั้งเดิมทางการ: `POST /v1/models/{model}:generateContent` (เข้ากันได้กับ `/v1beta/models/{model}:generateContent`) [Image Generation API](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. ตัวอย่างโค้ดส่งงานสร้างภาพ (POST)

* **HTTP Method**: `POST`
* **เส้นทางคำขอ**: `https://{{domain}}/v1/images/generations`
* **ส่วนหัวคำขอยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างภาพจากข้อความแบบคลาสสิก (พร้อมควบคุมอัตราส่วนและความละเอียด)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "สวนญี่ปุ่นท่ามกลางแสงแดด กลีบซากุระโปรยปราย สระน้ำใสสะอาด เอฟเฟกต์แสงและเงาละเอียดคมชัด สไตล์อนิเมะของมาโคโตะ ชินไค",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. สร้างภาพจากภาพ (Image-to-Image) / สร้างภาพจากภาพอ้างอิง

เอนจินสร้างภาพ Gemini รองรับการส่ง URL รูปภาพบนเว็บโดยตรงหรือข้อมูล `data:image/png;base64,...` เพื่อทำ Image-to-Image หรือการสร้างภาพโดยอ้างอิงหลายภาพ

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "วาดแมวตัวนี้ในภาพให้ดูไซไฟมากขึ้น เพิ่มดวงตาจักรกลเรืองแสง สไตล์ไซเบอร์พังก์สมจริง",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. การสร้างภาพจากภาพอ้างอิงหลายภาพ

เมื่อส่งภาพอ้างอิงหลายภาพ สามารถใช้อาร์เรย์ `image_urls` (หรืออาร์เรย์ `image`) เหมาะสำหรับการผสานองค์ประกอบหลายอย่าง เช่น ตัวละคร + ฉาก, สไตล์ + วัตถุหลัก เป็นต้น

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "อ้างอิงรูปลักษณ์ตัวละครจากภาพที่ 1 และฉากร้านกาแฟจากภาพที่ 2 ในสไตล์ภาพประกอบที่เป็นเอกภาพ แสงธรรมชาติโทนอุ่น",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

ยังรองรับการส่ง Base64 ผสมกันได้ด้วย (จัดรวมกับ URL เป็นอาร์เรย์ได้):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "นำบุคคลในภาพที่ 1 ไปวางในพื้นหลังของภาพที่ 2 โดยคงความสอดคล้องของแสงและเงา",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. สร้างภาพพร้อมเสริมการค้นหา (Search Grounding)

สามารถเปิดการค้นหาออนไลน์เพื่อช่วยดึงข้อมูลภาพล่าสุดมาประกอบการสร้างภาพได้

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "สร้างภาพออกแบบแนวคิดของสมาร์ตโฟนรุ่นใหม่ล่าสุดปี 2026 ที่แสดงหน้าจอโปร่งใส",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. เรียกสร้างภาพในรูปแบบ Gemini แบบดั้งเดิมทางการ (POST /v1/models/{model}:generateContent)

หากแอปพลิเคชันไคลเอ็นต์ของคุณ (เช่น Google GenAI SDK, ComfyUI, ปลั๊กอินเวิร์กโฟลว์ ฯลฯ) ใช้โครงสร้างคำขอแบบดั้งเดิมทางการของ Google สามารถส่งคำขอไปยังปลายทางทางการด้วยคีย์ API ของแพลตฟอร์มนี้ได้เลย:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "สวนญี่ปุ่นท่ามกลางแสงแดด กลีบซากุระโปรยปราย เอฟเฟกต์แสงและเงาละเอียดคมชัด สไตล์อนิเมะของมาโคโตะ ชินไค" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. พจนานุกรมพารามิเตอร์ฉบับสมบูรณ์

| พารามิเตอร์ | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **ใช่** | - | เช่น `gemini-3.1-flash-image-preview` |
| `prompt` | `string` | **ใช่** | - | คำอธิบายพรอมต์ของภาพ |
| `image` | `string / array` | ไม่ | - | URL หรือ Base64 ของภาพอ้างอิง (ภาพเดียวหรืออาร์เรย์) |
| `image_urls` | `array` | ไม่ | - | อาร์เรย์ URL ภาพอ้างอิงหลายภาพ ใช้แทน `image` ได้ แนะนำให้ใช้ฟิลด์นี้เมื่อมีหลายภาพ |
| `ratio` | `string` | ไม่ | `"1:1"` | อัตราส่วนภาพ: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"` มีความสำคัญเหนือ `size` |
| `resolution` | `string` | ไม่ | `"1k"` | ระดับความคมชัด: `"1k"` / `"2k"` / `"4k"` มีความสำคัญเหนือ `size` |
| `size` | `string` | ไม่ | - | รูปแบบเข้ากันได้: แบบมีโคลอน (เช่น `"16:9"`) หมายถึงอัตราส่วน แบบไม่มีโคลอน (เช่น `"1k"`) หมายถึงความละเอียด **ห้ามส่งค่าพิกเซลเช่น `"1024x1024"`** |
| `response_format` | `string` | ไม่ | `"url"` | `"url"` หรือ `"b64_json"` |
| `n` | `integer` | ไม่ | `1` | จำนวนภาพที่สร้าง |
| `google_search` | `boolean` | ไม่ | `false` | `true` เปิด / `false` ปิดการค้นหา Google |
| `google_image_search` | `boolean` | ไม่ | `false` | `true` เปิด / `false` ปิดการค้นหารูปภาพช่วยอ้างอิง |

---

## 3. ตัวอย่างผลลัพธ์ที่ส่งคืน (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
