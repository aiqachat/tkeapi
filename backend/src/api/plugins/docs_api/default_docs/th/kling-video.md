# การสร้างวิดีโอ Kling

เข้ากันได้กับ OpenAI: `POST /v1/video/generations` เส้นทางแบบดั้งเดิม (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (ดู [คู่มือโปรโตคอลแบบดั้งเดิม Kling AI]({{doc:kling-ai}}))

* **ส่งคำขอ**: `POST /v1/video/generations` หรือเส้นทางแบบดั้งเดิม `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **ตรวจสอบสถานะ**: เส้นทางเข้ากันได้ `GET /v1/video/generations/{task_id}` หรือ `/v1/tasks/{task_id}`; เส้นทางแบบดั้งเดิม `GET /tasks?task_ids=${task_id}`

---

## 1. ตัวอย่างโค้ดส่งงานสร้างวิดีโอ (POST)

* **HTTP Method**: `POST`
* **เส้นทางคำขอ**: `https://{{domain}}/v1/video/generations`
* **ส่วนหัวคำขอยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างวิดีโอจากข้อความแบบคลาสสิก
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "คืนฝนตกใต้แสงไฟนีออนของเมืองใหญ่ที่คึกคัก คนเดินถนนกางร่มเดินอย่างช้าๆ บนถนนที่มีน้ำขัง สไตล์ภาพยนตร์สมจริง แสงเงาเป็นประกาย",
    "negative_prompt": "ภาพเบลอ, คุณภาพต่ำ, แขนขาบิดเบี้ยว, ลายน้ำ",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. สร้างวิดีโอจากภาพแบบคลาสสิก (ควบคุมเฟรมแรกและเฟรมสุดท้าย)
ส่ง URL รูปภาพ 2 ภาพ: ภาพแรกเป็นเฟรมเริ่มต้น ภาพที่สองเป็นเฟรมสุดท้าย เพื่อสร้างการเปลี่ยนผ่านอย่างราบรื่นระหว่างสองภาพ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "เปลี่ยนผ่านอย่างนุ่มนวลจากบุคคลที่กำลังยิ้มในภาพแรกไปสู่สีหน้าประหลาดใจในภาพที่สอง การเคลื่อนไหวสมจริงและเป็นธรรมชาติ",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. การอ้างอิงหลายภาพแบบผสานรวม (เฉพาะ Kling-v3-omni)
`kling-v3-omni` รองรับการอ้างอิงหลายภาพ สามารถใช้รูปแบบอ็อบเจกต์เพื่อระบุ `role` ให้แต่ละภาพได้ (เช่น `first_frame`, `reference_image`)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "อ้างอิงตัวละครหญิงหลักจากภาพที่ 1 และฉากร้านกาแฟวินเทจจากภาพที่ 2 เพื่อสร้างฉากเคลื่อนกล้องเครนอย่างนุ่มนวล",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. การสร้างแบบมัลติโมดัลผสมภาพอ้างอิง + วิดีโออ้างอิง (เฉพาะ Kling-v3-omni)
สามารถส่งทั้งรูปภาพและวิดีโอเป็นข้อมูลอ้างอิงพร้อมกันได้ ใช้ `role` (หรือ `type` ที่เทียบเท่า) เพื่อระบุวัตถุประสงค์ของภาพได้แม่นยำยิ่งขึ้น
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "ให้บุคคลในภาพที่ 1 เป็นตัวเอก ถอดแบบท่วงท่าไทเก๊กจากวิดีโอที่ 2 อย่างสมบูรณ์แบบ การเคลื่อนไหวลื่นไหล ภาพคมชัดระดับ HD สไตล์สมจริง",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
รองรับข้อความ, เฟรมแรก/ต้น-ท้าย, ตัวอย่าง `480p` และอัปสเกล `1080p` (`4`–`45` วิ; ไม่รองรับภาพ/วิดีโอ/เสียงอ้างอิง):

* **ข้อความ / เฟรมต้น-ท้าย (`1080p`; ไม่ส่ง `images` เมื่อสร้างจากข้อความ; 1 ภาพ = เฟรมแรก, 2 = ต้น-ท้าย)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **ตัวอย่าง `480p` และอัปสเกล `1080p`** (ส่ง `resolution: "480p"` เกตเวย์จะเปิด `draft: true` ให้อัตโนมัติ และยังรองรับการระบุ `draft: true` เอง; ตอนอัปสเกลส่ง `draft_id` หรือ `draft_task_id` โดยใส่ `id` ของงานหรือ `/tasks` `outputs[0].id`):
```bash
# 1) สร้างตัวอย่าง 480p (ส่งเพียง resolution: "480p" ก็พอ)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) อัปสเกลจาก draft_id ตัวอย่างเป็น 1080p (รองรับ draft_task_id ด้วย)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. โพลล์ดึงผลลัพธ์ของงาน (GET)

* **เส้นทางคำขอ**: `/v1/video/generations/{task_id}` หรือ `/v1/tasks/{task_id}`
* **ตัวอย่างการเรียกใช้งาน**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. พจนานุกรมพารามิเตอร์ฉบับสมบูรณ์

| ชื่อพารามิเตอร์ที่เข้ากันได้กับ OpenAI | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **ใช่** | - | ชื่อโมเดลสร้างวิดีโอ เช่น `kling-v3-omni`, `kling-4.5` |
| `prompt` | `string` | **ใช่** | - | คำอธิบายการเคลื่อนไหวของฉาก สูงสุด 2,000 ตัวอักษร |
| `negative_prompt` | `string` | ไม่ | - | พรอมต์เชิงลบ ใช้หลีกเลี่ยงองค์ประกอบภาพที่ไม่ต้องการหรือจุดบกพร่องด้านคุณภาพ |
| `images` / `image_urls` | `array` | ไม่ | - | อาร์เรย์ลิงก์หรืออ็อบเจกต์ `{url, role/type}` (1 = เฟรมแรก, 2 = ต้น-ท้าย) v3 รองรับ `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` เฉพาะเฟรมแรก/ท้าย (ไม่รองรับภาพอ้างอิง) |
| `videos` | `array` | ไม่ | - | **(เฉพาะ v3-omni)** อาร์เรย์ลิงก์/อ็อบเจกต์อ้างอิงวิดีโอ |
| `resolution` | `string` | ไม่ | `"720p"` | ความละเอียด: v3 ใช้ `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` จริง `"1080p"` และ `"480p"` จะเปิดโหมดตัวอย่างอัตโนมัติ |
| `ratio` | `string` | ไม่ | `"16:9"` | สัดส่วนวิดีโอ: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` เพิ่ม `"21:9"`, `"4:3"`, `"3:4"`) |
| `duration` | `integer` | ไม่ | `5` | ความยาว (วินาทีจำนวนเต็ม: v3 `3`–`15`, `kling-4.5` `4`–`45`) |
| `draft` | `boolean` | ไม่ | `false` | **(kling-4.5 ไม่บังคับ)** เปิดอัตโนมัติเมื่อเลือก `"480p"` และยังรองรับ `true`; ห้ามส่งเมื่ออัปสเกล |
| `draft_id` / `draft_task_id` | `string` | ไม่ | - | **(kling-4.5)** รหัสตัวอย่างเมื่ออัปสเกลเป็น `1080p` (`draft_id` เป็นฟิลด์ทางการ รองรับ `draft_task_id`; ใช้ `id` หรือ `/tasks` `outputs[0].id`; ห้ามส่ง `duration`, `ratio`, `draft`, `generate_audio`) |
| `generate_audio` | `boolean` | ไม่ | `false` | `true` สร้างเอฟเฟกต์เสียงประกอบ / `false` ไม่มีเสียง |
| `camera_control` | `object` | ไม่ | - | การควบคุมมุมกล้อง สามารถมี `pan`, `tilt`, `zoom`, `roll` ฯลฯ |

---

## 4. ตัวอย่างผลลัพธ์ที่ส่งคืน (200 OK)

* **การตอบกลับเมื่อส่งงาน**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **การตอบกลับเมื่อตรวจสอบผลลัพธ์ (เสร็จสมบูรณ์)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
