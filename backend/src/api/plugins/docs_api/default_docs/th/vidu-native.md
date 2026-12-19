# คู่มือโปรโตคอลเนทีฟทางการของ Vidu

หากไคลเอนต์ของคุณใช้งาน SDK ทางการของ Vidu หรือ Payload คำขอแบบเนทีฟอยู่แล้ว คุณสามารถชี้ Base URL มายังแพลตฟอร์มนี้โดยตรง และใช้งานพาธกับฟิลด์เนทีฟทางการของ Vidu ได้อย่างราบรื่น [ศูนย์เอกสารนักพัฒนา Vidu](https://platform.vidu.cn/docs)

### 1. อินเทอร์เฟซโมเดลวิดีโอ (แบบดั้งเดิมทางการ)
* **สร้างวิดีโอจากข้อความ (Text-to-Video)**: `POST /ent/v2/text2video` (ต้องเลือกใช้โมเดลที่รองรับการสร้างจากข้อความ เช่น `viduq2`)
* **สร้างวิดีโอจากรูปภาพ (Image-to-Video)**: `POST /ent/v2/img2video` (รองรับโดย `viduq4-preview`, `viduq2` เป็นต้น)
* **สร้างวิดีโอจากเฟรมแรกและเฟรมสุดท้าย (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (ต้องเลือกใช้โมเดลที่รองรับเฟรมแรก-เฟรมสุดท้าย เช่น `viduq2`)
* **สร้างวิดีโอจากสื่ออ้างอิง (Reference-to-Video)**: `POST /ent/v2/reference2video` (รองรับโดยโมเดลอ้างอิงหลายตัวแบบ/เสียง เช่น `viduq4-preview`)
* **ตรวจสอบสถานะงานและ Polling ผลลัพธ์**: `GET /ent/v2/tasks/{id}/creations`

### 2. การยืนยันตัวตนและข้อกำหนดทั่วไป
* **วิธีการยืนยันตัวตน**: แนบโทเคน Bearer ใน Request Header เสมอ:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **การตอบกลับเมื่อสร้างงาน**: ประกอบด้วยหมายเลขงาน `task_id`, ประเภทงาน `type`, สถานะ `state: "created"`, ชื่อโมเดล `model` และพารามิเตอร์ที่ส่งเข้าไป
* **การตอบกลับเมื่อ Polling**: ประกอบด้วยรหัสงานหลัก `id`, ประเภทงาน `type`, สถานะงาน `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), รหัสข้อผิดพลาด `err_code` และรายการผลลัพธ์ `creations` (รวมถึง `id`, `url`, `cover_url` ของวิดีโอที่สร้างแต่ละรายการ)

### 3. ตัวอย่างการเรียกแบบเนทีฟ (Curl)

#### A. ส่งงานสร้างวิดีโอจากรูปภาพ (ตัวอย่างเช่น viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "เด็กสาวในภาพหันศีรษะแล้วยิ้ม สายลมพัดเส้นผมพลิ้วไหว การเคลื่อนไหวสมจริงเป็นธรรมชาติ",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. ส่งงานสร้างวิดีโอจากข้อความ (ต้องใช้โมเดลที่รองรับข้อความ)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "บนทุ่งหญ้าสีเขียวชอุ่มที่มีสายลมพัดผ่าน ลูกสุนัขชิบะอินุสุดน่ารักวิ่งเล่นอย่างมีความสุข แสงแดดสดใส ภาพคมชัดระดับอัลตราเอชดี",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Polling สถานะงาน
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. หมายเหตุด้านความเข้ากันได้
* หากคุณใช้แอปพลิเคชันมาตรฐานทั่วไปหรือ OpenAI SDK สามารถใช้งานผ่าน `/v1/video/generations` ต่อไปได้
* หากคุณเชื่อมต่อกับ SDK ทางการของ Vidu หรือสคริปต์รูปแบบทางการอยู่แล้ว ให้เรียกใช้งาน `/ent/v2/*` ได้โดยตรง
* ทั้งสองช่องทางโปรโตคอลใช้สิทธิ์คีย์ API การจัดสรรโหลดช่องทาง และระบบคิดค่าบริการชุดเดียวกัน
