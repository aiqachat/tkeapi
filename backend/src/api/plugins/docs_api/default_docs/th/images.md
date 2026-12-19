# อินเทอร์เฟซการสร้างและแก้ไขภาพ

อินเทอร์เฟซสร้างภาพที่เข้ากันได้กับ OpenAI เรียกใช้ตามพารามิเตอร์และตัวอย่างด้านล่างได้เลย

### 1. การสร้างภาพ (Image Generations)
* **เส้นทาง**: `/v1/images/generations`
* **เมธอดคำขอ**: `POST`

#### คำอธิบายพารามิเตอร์คำขอหลัก
| ชื่อพารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | `string` | ใช่ | ชื่อโมเดลสร้างภาพ เช่น `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | ใช่ | พรอมต์ข้อความอธิบายลักษณะภาพ |
| `n` | `integer` | ไม่ | จำนวนภาพที่สร้าง (ค่าเริ่มต้น `1` หมายเหตุ: Volcengine Seedream 5.0 Flash / Pro รองรับเฉพาะภาพเดี่ยว `n=1` หากต้องการชุดภาพให้ใช้ `seedream-5.0-lite` หรือ 4.5) |
| `size` | `string` | ไม่ | ขนาดพิกเซล (เช่น `1024x1024`, `1536x1024`, `1024x1536`, `auto`) เลือกใช้คู่กับ `resolution` อย่างใดอย่างหนึ่ง |
| `resolution` | `string` | ไม่ | ระดับความคมชัด: `1k` / `2k` / `4k` (ตามที่โมเดลรองรับ) เลือกใช้แทน `size` ได้ |
| `response_format` | `string` | ไม่ | `url` (ค่าเริ่มต้น) หรือ `b64_json` เกตเวย์จะปรับให้เข้ากับอัปสตรีมอัตโนมัติและส่งคืน URL ภาพหรือข้อมูล Base64 ตามรูปแบบที่ระบุ |
| `output_format` | `string` | ไม่ | รูปแบบไฟล์ภาพ: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | ไม่ | `true` เพิ่มลายน้ำ / `false` ไม่เพิ่ม (ไม่ระบุใช้ค่าเริ่มต้นของโมเดล) |
| `web_search` | `boolean` | ไม่ | `true` เปิด / `false` ปิดการค้นหาเว็บ (ค่าเริ่มต้น `false`; ใช้กับ Volcengine/Gemini ฯลฯ) |
| `ratio` | `string` | ไม่ | อัตราส่วนภาพ: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (ใช้กับ Gemini/Kling ฯลฯ) |
| `image` | `string / array` | ไม่ | URL ภาพอ้างอิงหรืออาร์เรย์ URL สำหรับ Image-to-Image (ส่วนขยายโปรโตคอล OpenAI สามารถส่งลิงก์ภาพบนเว็บได้ รองรับภาพเดียวหรือหลายภาพ) |
| `image_urls` | `array` | ไม่ | อาร์เรย์ URL ภาพอ้างอิงสำหรับ Image-to-Image ใช้เมื่อต้องการระบุภาพอ้างอิงหลายภาพ ต้องอยู่ในรูปแบบอาร์เรย์ |

> สำหรับภาพ Alibaba Qwen (`qwen-image-3.0-pro`) โปรดดูรายละเอียดที่ **[การสร้างภาพ Qwen]({{doc:wan-image}})**

#### ตัวอย่างการเรียกสร้างภาพด้วย Curl (Text-to-Image)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "แมวนักบินอวกาศที่ลอยอยู่ในอวกาศ สไตล์ไซเบอร์พังก์สมจริง",
    "size": "1024x1024",
    "n": 1
  }'
```

#### ตัวอย่างการตอบกลับ (ส่งคืน URL ภาพโดยตรง)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. การแก้ไขภาพและวาดซ่อมเฉพาะจุด (Image Edits)
* **เส้นทาง**: `/v1/images/edits`
* **เมธอดคำขอ**: `POST`

รองรับการส่งภาพพื้นฐาน (Image) และมาสก์ (Mask) ร่วมกับพรอมต์เพื่อลบและวาดซ่อมเฉพาะจุด รองรับการส่งพารามิเตอร์สองวิธีต่อไปนี้:

#### A. วิธีส่งพารามิเตอร์ JSON แบบเรียบง่าย (ส่ง URL ภาพบนเว็บโดยตรง)
นี่คือความสามารถที่เกตเวย์ขยายเพิ่มเติมเพื่อช่วยให้พัฒนาได้ง่ายขึ้น คุณไม่จำเป็นต้องจัดการอัปโหลดไฟล์แบบ multipart ที่ยุ่งยาก แต่สามารถส่ง URL ของภาพบนเว็บใน JSON Payload ได้โดยตรง
*ตัวอย่างการเรียกใช้งาน:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "เพิ่มหมวกไหมพรมสีแดงในบริเวณที่ระบายมาสก์ไว้ พร้อมรักษาแสงและเงาให้กลมกลืนกับพื้นหลัง",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. วิธีส่งพารามิเตอร์ Form-Data มาตรฐาน OpenAI (อัปโหลดไฟล์ไบนารีในเครื่อง)
เข้ากันได้ 100% กับข้อกำหนดแบบดั้งเดิมทางการของ OpenAI เหมาะสำหรับสถานการณ์ที่ไคลเอ็นต์อัปโหลดภาพจากเครื่องโดยตรง
*ตัวอย่างการเรียกใช้งาน:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=เพิ่มหมวกไหมพรมสีแดงในบริเวณที่ระบายมาสก์ไว้ พร้อมรักษาแสงและเงาให้กลมกลืนกับพื้นหลัง" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. การสร้างภาพจากภาพ (Image-to-Image) และการอ้างอิงหลายภาพ
สามารถส่งภาพอ้างอิงผ่าน `image` หรือ `image_urls` เพื่อทำ Image-to-Image / อ้างอิงหลายภาพ (`role` และ `type` มีความหมายเทียบเท่ากัน):

* **Image-to-Image ภาพเดียว** (ส่งภาพเพียง 1 ภาพ):
  ใช้เป็นภาพอ้างอิงเดียวเพื่อทำ Image-to-Image
  *ตัวอย่างการเรียกใช้งาน:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "เปลี่ยนสีขนของแมวตัวนี้เป็นสีเหลืองทอง สไตล์สมจริง",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **การสร้างภาพอ้างอิงหลายภาพ / อ้างอิงตัวแบบ** (ส่งหลายภาพ):
  ใช้เป็นการอ้างอิงหลายภาพ / อ้างอิงตัวแบบ
  *ตัวอย่างการเรียกใช้งาน:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "ผสานตัวละครจากภาพที่ 1 เข้ากับฉากถนนไซเบอร์พังก์ในภาพที่ 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **การประกาศบทบาทภาพอย่างชัดเจน (ไม่บังคับ)**:
  หากต้องการระบุวัตถุประสงค์ของภาพอย่างแม่นยำ สามารถส่งองค์ประกอบเป็นอ็อบเจกต์ที่มีฟิลด์ `role` หรือ `type` ที่เทียบเท่ากัน:
  *ตัวอย่างการเรียกใช้งาน:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "วาดภาพใหม่โดยอ้างอิงตัวละครจากภาพที่ 1",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
