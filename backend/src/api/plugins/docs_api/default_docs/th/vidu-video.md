# การสร้างวิดีโอ Vidu

โมเดลวิดีโอระดับเรือธงของ Vidu อย่าง `viduq4-preview` มุ่งเน้นการสร้างวิดีโอความละเอียดสูงในโหมด **สร้างวิดีโอจากรูปภาพ (ขับเคลื่อนด้วยเฟรมแรก) และสร้างวิดีโออ้างอิงหลายตัวแบบ/เสียง (reference2video)**

แพลตฟอร์มรองรับการเชื่อมต่อทั้งสองรูปแบบอย่างเต็มรูปแบบ:
* **โปรโตคอลที่รองรับ OpenAI**: ส่งงาน `POST /v1/video/generations`, ตรวจสอบผล `GET /v1/video/generations/{task_id}`
* **โปรโตคอลเนทีฟทางการของ Vidu**: ส่งงาน `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, ตรวจสอบผล `GET /ent/v2/tasks/{id}/creations`

> [!NOTE]
> **คำอธิบายขอบเขตความสามารถของโมเดล**:
> `viduq4-preview` มุ่งเน้นการสร้างวิดีโอจากรูปภาพและอ้างอิงตัวแบบคุณภาพสูง โดย**ไม่รองรับการสร้างวิดีโอจากข้อความล้วน (text2video) และการสร้างแบบกำหนดเฟรมแรกและเฟรมสุดท้าย (start-end2video)**
> * เมื่อส่งคำขอ ต้องระบุรูปภาพอ้างอิงใน `images` อย่างน้อย 1 รูป
> * หากต้องการใช้งานแบบข้อความล้วนหรือควบคุมเฟรมแรก-เฟรมสุดท้าย โปรดเลือกโมเดล Vidu ที่รองรับฟีเจอร์ดังกล่าว (เช่น `viduq2` เป็นต้น) และเรียกใช้ Endpoint ที่ตรงกัน (เช่น `POST /ent/v2/text2video` หรือ `POST /ent/v2/start-end2video`)

---

## 1. ตัวอย่างโค้ดส่งงานสร้างวิดีโอ (POST)

* **HTTP Method**: `POST`
* **Header ยืนยันตัวตน**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. สร้างวิดีโอจากรูปภาพแบบคลาสสิก (ขับเคลื่อนด้วยเฟรมแรก)
ส่งรูปภาพ 1 รูปเป็นเฟรมแรกของวิดีโอ โมเดลจะสร้างการเคลื่อนไหวและการเคลื่อนกล้องที่สมจริงเป็นธรรมชาติตาม Prompt

**การเรียกผ่านอินเทอร์เฟซที่รองรับ OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "เด็กสาวในภาพหันศีรษะแล้วยิ้ม สายลมพัดเส้นผมพลิ้วไหว เงาไม้ไหวเอน แสงเงาระดับภาพยนตร์ การเคลื่อนไหวสมจริงเป็นธรรมชาติ",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**การเรียกผ่าน Endpoint เนทีฟทางการของ Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "เด็กสาวในภาพหันศีรษะแล้วยิ้ม สายลมพัดเส้นผมพลิ้วไหว เงาไม้ไหวเอน แสงเงาระดับภาพยนตร์ การเคลื่อนไหวสมจริงเป็นธรรมชาติ",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. สร้างวิดีโออ้างอิงหลายตัวแบบพร้อมอินพุตเสียง (reference2video)
ส่งภาพอ้างอิงตัวแบบ/ตัวละคร 1 ภาพหรือหลายภาพ และสามารถส่งลิงก์เสียงอ้างอิงผ่าน `audios` (รองรับ OpenAI) หรือ `sounds` (เนทีฟ Vidu) เพื่อชี้นำท่าทางและบรรยากาศเสียงในวิดีโอได้

**การเรียกผ่านอินเทอร์เฟซที่รองรับ OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "อ้างอิงรูปลักษณ์ตัวเอกในภาพที่ 1 กำลังร่ายรำกระบี่ในป่าไผ่โบราณ ท่วงท่าแม่นยำพลิ้วไหว สอดคล้องกับจังหวะดนตรีประกอบ",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**การเรียกผ่าน Endpoint เนทีฟทางการของ Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "อ้างอิงรูปลักษณ์ตัวเอกในภาพที่ 1 กำลังร่ายรำกระบี่ในป่าไผ่โบราณ ท่วงท่าแม่นยำพลิ้วไหว สอดคล้องกับจังหวะดนตรีประกอบ",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. โพลล์ดึงผลลัพธ์ของงาน (GET)

* **Endpoint ตรวจสอบสถานะแบบเนทีฟทางการ**: `/ent/v2/tasks/{id}/creations`
* **Endpoint ตรวจสอบสถานะแบบรองรับ OpenAI**: `/v1/video/generations/{task_id}` หรือ `/v1/tasks/{task_id}`

### ตัวอย่างการเรียกใช้
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. พจนานุกรมพารามิเตอร์ฉบับสมบูรณ์

| ชื่อพารามิเตอร์แบบ OpenAI | ชื่อพารามิเตอร์เนทีฟทางการ Vidu | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **ใช่** | - | ชื่อโมเดลสร้างวิดีโอ เช่น `viduq4-preview` เป็นต้น |
| `images` / `image_urls` | `images` | `array` | **ใช่** | - | อาร์เรย์ URL รูปภาพอ้างอิง ใช้สำหรับเฟรมแรก (`img2video` ส่ง 1 ภาพ) หรือภาพอ้างอิงตัวแบบ (`reference2video` ส่ง 1~หลายภาพ) (หมายเหตุ: `viduq4-preview` ไม่รองรับเฟรมแรก-เฟรมสุดท้าย) |
| `prompt` | `prompt` | `string` | ไม่ | - | ข้อความอธิบายการเคลื่อนไหวในภาพและการเคลื่อนกล้อง |
| `audios` | `sounds` | `array` | ไม่ | - | อาร์เรย์ลิงก์เสียงอ้างอิง (ความสามารถเฉพาะใน `reference2video`) |
| `resolution` | `resolution` | `string` | ไม่ | `"540p"` | ความละเอียดวิดีโอ เลือกได้ `"540p"`, `"720p"`, `"1080p"` |
| `ratio` | `aspect_ratio` | `string` | ไม่ | `"16:9"` | อัตราส่วนภาพวิดีโอ เลือกได้ `"16:9"`, `"9:16"`, `"1:1"` |
| `duration` | `duration` | `integer` | ไม่ | `5` | ความยาววิดีโอที่สร้าง (วินาที) รองรับ 3, 5, 8 เป็นต้น |
| `generate_audio` | `audio` | `boolean` | ไม่ | `false` | `true` สร้างเสียงและดนตรีประกอบ / `false` ไม่มีเสียง |
| - | `off_peak` | `boolean` | ไม่ | `false` | `true` สร้างนอกช่วงเวลาเร่งด่วน (ต้นทุนต่ำกว่า) / `false` สร้างปกติ |
| `seed` | `seed` | `integer` | ไม่ | - | จำนวนเต็ม Seed แบบสุ่ม (`0` หรือไม่ระบุคือสุ่ม, ค่าเดิมทำซ้ำผลลัพธ์ได้) |

---

## 4. ตัวอย่างผลลัพธ์ที่ส่งคืน (200 OK)

* **การตอบกลับการส่งงานแบบเนทีฟทางการ (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "เด็กสาวในภาพหันศีรษะแล้วยิ้ม...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **การตอบกลับการตรวจสอบสถานะแบบเนทีฟทางการ (สร้างเสร็จสิ้น) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
