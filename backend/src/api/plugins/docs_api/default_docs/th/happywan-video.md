# สร้างวิดีโอ HappyWan

โมเดลวิดีโอครบวงจรของ Alibaba Bailian อย่าง `happywan` (มาตรฐาน) และ `happywan-prime` (ความเร็วสูง) รองรับ `480P`–`1080P` สูงสุด `45s` พร้อมเสียง ทั้งข้อความเป็นวิดีโอ เฟรมแรก/สุดท้าย มัลติโมดอลอ้างอิง แก้ไข และต่อความยาว เอกสารทางการ: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference)

- **เข้ากันได้กับ OpenAI (แนะนำ)**: ส่ง `POST /v1/video/generations`; ตรวจสอบ `GET /v1/video/generations/{task_id}` (หรือ `/v1/tasks/{task_id}`)
- **เส้นทางตรง Bailian**: ส่ง `POST /api/v1/services/aigc/video-generation/video-synthesis` (ต้องใส่ `X-DashScope-Async: enable`); ตรวจสอบ `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **ค่าเริ่มต้นและขีดจำกัด**: `1080P`, `duration: -1` (อัตโนมัติ หรือ `2`–`45`), `ratio: "adaptive"`, `audio: true` (ราคาเดียวกันทั้งเปิด/ปิดเสียง), `output_format: "mp4"`; ขีดจำกัด: ภาพ ≤ 50, วิดีโอ ≤ 10, เสียง ≤ 10
> - **การใช้ร่วมกันและภาพเดี่ยว**: ห้ามผสม `first_frame` / `last_frame` กับ `reference_*` หากมีวิดีโอ/เสียง หรือ `reference_task_type` (`reference` / `edit` / `extend`) ภาพเดี่ยวจะแปลงเป็น `reference_image` อัตโนมัติ

---

## 1. เชื่อมต่อแบบเข้ากันได้กับ OpenAI (POST)

### A. ข้อความเป็นวิดีโอ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "ลูกแมววิ่งบนหลังคาใต้แสงจันทร์ พร้อมแสงไฟนีออนไกลๆ มุมกล้องแบบภาพยนตร์",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. เฟรมแรกและสุดท้าย (พร้อมคืนเฟรมสุดท้าย)
> 1 URL = `first_frame`, 2+ URL = `reference_image`; สำหรับเฟรมแรก/สุดท้ายให้ระบุ `role`

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "กล้องเคลื่อนจากทุ่งดอกไม้ยามเช้าสู่พระอาทิตย์ตกสีทองเหนือทะเลหมอก",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. อ้างอิงมัลติโมดอล (ภาพ + วิดีโอ + เสียง)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "ใช้ท่าทางจากวิดีโอ 1 กับตัวละครในภาพ 1 และฉากภาพ 2 ให้เข้ากับเสียง 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. แก้ไขและต่อความยาววิดีโอ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "เปลี่ยนวิดีโอ 1 เป็นแอนิเมชันดินน้ำมันโดยคงท่าทางและเสียงต้นฉบับไว้",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **ต่อความยาว**: เปลี่ยน `reference_task_type` เป็น `"extend"`, คง `ratio: "adaptive"` และส่งเฉพาะ `videos`

---

## 2. ตรวจสอบผลลัพธ์ (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. ตารางพารามิเตอร์

| พารามิเตอร์ | ชนิด | จำเป็น | ค่าเริ่มต้น | คำอธิบาย |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **ใช่** | - | `happywan` (มาตรฐาน) หรือ `happywan-prime` (ความเร็วสูง) |
| `prompt` | `string` | ไม่ | - | ข้อความพรอมต์ (จำเป็นเมื่อไม่มี `media`) |
| `images` / `image_urls` | `array` | ไม่ | - | URL หรือ `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | ไม่ | - | URL วิดีโอ / เสียงอ้างอิง (อย่างละ ≤ 10; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | ไม่ | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, เฉพาะ `videos`) |
| `resolution` / `size` | `string` | ไม่ | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | ไม่ | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | ไม่ | `-1` | `-1` (อัตโนมัติ) หรือจำนวนเต็ม `2`–`45` วินาที |
| `audio` / `generate_audio` | `boolean` | ไม่ | `true` | `true` สร้างแทร็กเสียง / `false` ไม่มีเสียง (ราคาเท่ากัน) |
| `output_format` | `string` | ไม่ | `"mp4"` | `mp4` หรือ `mov` |
| `return_last_frame` | `boolean` | ไม่ | `false` | `true` ส่งคืนลิงก์ JPEG เฟรมสุดท้าย / `false` ไม่ส่งคืน |
| `watermark` / `seed` | `bool/int` | ไม่ | `false/-` | `watermark`: `true` เพิ่มลายน้ำ / `false` ไม่เพิ่ม; `seed`: จำนวนเต็ม Seed แบบสุ่ม |

---

## 4. เส้นทางตรง Bailian (ย้าย SDK)

ผู้ใช้ DashScope SDK **เพียงเปลี่ยน Base URL เป็น `https://{{domain}}`** พร้อมโทเคนของคุณ (ตรวจสอบด้วย `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "ฉากเต้นสตรีทแดนซ์กับตัวละครภาพ 1 และท่าทางวิดีโอ 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. ตัวอย่างผลลัพธ์

**ส่งคำขอ**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**เสร็จสมบูรณ์**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

การ Polling แบบอะซิงโครนัสอาจส่งคืน `"status": "failed"` แม้จะได้ HTTP 200 ดูรายละเอียดเพิ่มเติมได้ที่ [รหัสข้อผิดพลาดและการแก้ไขปัญหาเกตเวย์]({{error_codes_href}})
