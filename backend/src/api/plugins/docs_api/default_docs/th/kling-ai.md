# คู่มือโปรโตคอลแบบดั้งเดิมของ Kling AI

เส้นทางโปรโตคอลแบบดั้งเดิมทางการของ Kling เรียกใช้ด้วยคีย์ API ของแพลตฟอร์มนี้ได้เลย [Image Generation API](https://klingai.com/document-api/apiReference/model/OmniImage) | [Video Generation API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. อินเทอร์เฟซโมเดลวิดีโอ (แบบดั้งเดิมทางการ)
* **สร้างวิดีโอจากข้อความ**: `/text-to-video/{model_id}` (`POST`)
* **สร้างวิดีโอจากภาพ**: `/image-to-video/{model_id}` (`POST`)
* **อ้างอิงวิดีโอสร้างวิดีโอ Omni**: `/omni-video/{model_id}` (`POST`)
* **แปลงตัวอย่างเป็นวิดีโอจริง**: `/draft-to-video/{model_id}` (`POST`)
* **ตรวจสอบสถานะงาน**: `/tasks?task_ids={task_id}` (`GET`)

*หมายเหตุ: อินเทอร์เฟซตรวจสอบรองรับการสอบถามสถานะงานเดี่ยวหรือแบบกลุ่มผ่านพารามิเตอร์คิวรี URL `task_ids`*

### 2. ตัวอย่างแบบดั้งเดิม Kling 4.5 (`kling-4.5`)
รองรับข้อความ เฟรมแรก/ต้น-ท้าย และแปลงตัวอย่าง (`1080p` จริง, `480p` ตัวอย่างโดยไม่ต้องส่ง `draft`, `4`–`45` วิ, สัดส่วน `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; ไม่รองรับภาพ/วิดีโอ/เสียงอ้างอิง) ดูการใช้งาน OpenAI ได้ที่ [การสร้างวิดีโอ Kling]({{doc:kling-video}})

* **สร้างวิดีโอจากข้อความ** (`POST /text-to-video/kling-4.5`; ตั้ง `resolution: "480p"` เพื่อสร้างตัวอย่าง):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **สร้างวิดีโอจากภาพ / เฟรมต้น-ท้าย** (`POST /image-to-video/kling-4.5`; ใส่ `prompt` ใน `contents` ไม่มี `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **แปลงตัวอย่างเป็นวิดีโอจริง (`1080p`)** (`POST /draft-to-video/kling-4.5`; ใช้ `draft_id` จาก `/tasks` `data[0].outputs[0].id` หรือ `id` ของงาน):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **ตรวจสอบสถานะงาน** (`GET /tasks?task_ids={task_id}` คืนค่ารูปแบบ Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. อินเทอร์เฟซโมเดลภาพ
* **สร้างภาพจากข้อความ/ภาพมาตรฐาน**: `/v1/images/generations` (`POST`)
* **สร้างภาพจากหลายภาพ**: `/v1/images/multi-image2image` (`POST`)
* **สร้างภาพ Omni**: `/v1/images/omni-image` (`POST`)
* **ตรวจสอบสถานะงาน**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. เอกสารอ้างอิงทางการของ Kling
สำหรับโครงสร้างเพย์โหลดคำขอโดยละเอียด (เช่น การควบคุมมุมกล้อง `camera_control`, การควบคุมอัตราส่วน `aspect_ratio`, ภาพเฟรมต้นและท้าย ฯลฯ) โปรดเทียบกับมาตรฐานทางการ คุณสามารถเปิดไปยังคำอธิบายเอกสารทางการได้ที่นี่:
* [ข้อกำหนด Kling 4.5 ข้อความสู่คลิป](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [ข้อกำหนด Kling 4.5 ภาพสู่คลิป](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [ข้อกำหนด Kling 4.5 ตัวอย่างสู่คลิปจริง](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [ข้อกำหนดทางการ Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [ข้อกำหนดทางการ Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)