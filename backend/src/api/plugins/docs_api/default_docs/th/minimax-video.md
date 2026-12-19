# การสร้างวิดีโอ MiniMax

รองรับมาตรฐาน OpenAI: `POST /v1/video/generations` พาธแบบเนทีฟ: `/v2/video_generation` [API การสร้างวิดีโอ](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 รองรับการสร้างวิดีโอจากข้อความ (Text-to-Video) การสร้างวิดีโอจากรูปภาพเฟรมแรก/เฟรมสุดท้าย และการสร้างวิดีโอโดยอ้างอิงสื่อมัลติโมดอล (รูปภาพ/วิดีโอ/เสียง) ปัจจุบันรองรับการเรียกใช้งาน 2 รูปแบบ:

- รองรับมาตรฐาน OpenAI: ส่งงานผ่าน `POST /v1/video/generations` และตรวจสอบผลลัพธ์ผ่าน `GET /v1/video/generations/{task_id}`
- เนทีฟทางการของ MiniMax: ส่งงานผ่าน `POST /v2/video_generation` และตรวจสอบผลลัพธ์ผ่าน `GET /v2/query/video_generation/{task_id}`

> **โหมดที่ไม่สามารถใช้ร่วมกันได้**: ไม่สามารถใช้โหมดเฟรมแรก/เฟรมสุดท้าย (`first_frame`/`last_frame`) ร่วมกับโหมดอ้างอิงสื่อ (`reference_image`/`reference_video`/`reference_audio`) ในคำขอเดียวกันได้

---

## 1. การเชื่อมต่อแบบรองรับ OpenAI (POST)

* **HTTP Method**: `POST`
* **เส้นทางคำขอ**: `https://{{domain}}/v1/video/generations`
* **ส่วนหัวคำขอยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างวิดีโอจากข้อความ (Text-to-Video)

สำหรับการสร้างวิดีโอจากข้อความ จำเป็นต้องระบุ `ratio` และห้ามตั้งค่าเป็น `adaptive`

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "ตัวอย่างภาพยนตร์ไซไฟอวกาศระดับมหากาพย์: กัปตันหญิงยืนอยู่ลำพังหน้าหน้าต่างสังเกตการณ์ กองยานวาร์ปจากไป สะพานเดินเรือสั่นสะเทือน ทิ้งเธอไว้เบื้องหลัง",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. สร้างวิดีโอจากรูปภาพ (เฟรมแรก / เฟรมแรกและเฟรมสุดท้าย)

รูปภาพ 1 รูปจะถือเป็นเฟรมแรกโดยค่าเริ่มต้น รูปภาพ 2 รูปจะถือเป็นเฟรมแรกและเฟรมสุดท้ายโดยค่าเริ่มต้น หรือสามารถระบุ `role` อย่างชัดเจนได้

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "กล้องค่อย ๆ เคลื่อนเข้าหาตัวละครด้านหลัง ไอน้ำจากชามราเม็งลอยฟุ้งหนาขึ้น การเคลื่อนไหวดูเป็นธรรมชาติและต่อเนื่อง",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

ตัวอย่างการระบุบทบาท (role) อย่างชัดเจน:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "ตัวละครค่อย ๆ หันกลับมาแล้วยิ้ม กล้องซูมเข้าเล็กน้อย",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. สร้างวิดีโอโดยอ้างอิงหลายรูปภาพ

ใช้ `role: "reference_image"` (สามารถใช้ `type` แทนได้เช่นเดียวกัน) ในโหมดอ้างอิงสื่อไม่สามารถส่งเฟรมแรก/เฟรมสุดท้ายร่วมด้วยได้

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "อ้างอิงรูปลักษณ์ตัวละครจากรูปภาพที่ 1 และฉากร้านกาแฟจากรูปภาพที่ 2 กล้องเครนเคลื่อนที่อย่างนุ่มนวล ตัวละครถือแก้วกาแฟเดินมานั่ง",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. การอ้างอิงมัลติโมดอล รูปภาพ + วิดีโอ + เสียง

ต้องมีรูปภาพอ้างอิงหรือวิดีโออ้างอิงอย่างน้อย 1 รายการ ไม่สามารถส่งเฉพาะไฟล์เสียงเพียงอย่างเดียวได้

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "ตัวละครพูดว่า: ล่องลอยไปตามสายลม ใช้ชีวิตอยู่กับปัจจุบัน น้ำเสียงตามเสียงอ้างอิง การเคลื่อนไหวตามวิดีโออ้างอิง",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. ผลลัพธ์การ Polling แบบรองรับ OpenAI (GET)

* **เส้นทางคำขอ**: `/v1/video/generations/{task_id}` หรือ `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. ตัวอย่างเส้นทางเนทีฟทางการของ MiniMax

เส้นทางแบบเนทีฟเหมาะสำหรับไคลเอนต์ที่เชื่อมต่อกับ SDK หรือ Payload คำขอทางการของ MiniMax อยู่แล้ว เพียงเปลี่ยน Base URL และการยืนยันตัวตน ก็ใช้งานได้ทันทีโดยไม่ต้องแปลงเป็นรูปแบบ OpenAI

### A. ส่งงานแบบเนทีฟ

* **พาธคำขอ**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "ค่ำคืนที่ฝนตกท่ามกลางแสงนีออนในเมือง กล้องค่อย ๆ เคลื่อนเข้าไปใกล้ขณะที่บุคคลหันมามองกล้อง" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. ตรวจสอบสถานะงานแบบเนทีฟ

* **พาธคำขอ**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. พจนานุกรมพารามิเตอร์ฉบับสมบูรณ์

| ชื่อพารามิเตอร์ | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **ใช่** | - | โมเดลวิดีโอ ปัจจุบันในช่องทาง V2 คือ `MiniMax-H3` (อ้างอิงตามชื่อโมเดลจริงที่แสดงบนแพลตฟอร์ม) |
| `prompt` | `string` | จำเป็นเมื่อใช้แบบ OpenAI | - | คำอธิบายข้อความ ใช้เมื่อเรียกผ่านเส้นทางแบบรองรับ OpenAI |
| `images` / `image_urls` | `array` | ไม่ | - | URL รูปภาพหรือ `{url, role}` ค่าเริ่มต้น: 1 รูป → `first_frame`, 2 รูป → เฟรมแรกและเฟรมสุดท้าย, 3+ รูป → `reference_image` ใช้บทบาท `first_frame`/`last_frame`/`reference_image` (`type` ใช้แทนกันได้) อ้างอิงได้สูงสุด 9 รูป |
| `videos` | `array` | ไม่ | - | URL วิดีโออ้างอิงหรืออ็อบเจกต์ ค่าเริ่มต้น `role=reference_video` สูงสุด 3 คลิป ความยาวประมาณ 2–15 วินาทีต่อคลิป ความยาวรวม ≤15 วินาที |
| `audios` | `array` | ไม่ | - | เสียงอ้างอิง ค่าเริ่มต้น `role=reference_audio` สูงสุด 3 คลิป ไม่สามารถใช้เป็นสื่ออ้างอิงเพียงอย่างเดียวได้ |
| `content` | `array` | แนะนำสำหรับเนทีฟ | - | อาร์เรย์มัลติโมดอล หากส่งมาพร้อมกับฟิลด์แบบแบน (Flat fields) จะยึดตาม `content` เป็นหลัก เหมาะสำหรับเส้นทางเนทีฟทางการของ MiniMax |
| `resolution` | `string` | **ใช่*** | - | `768P` หรือ `2K` |
| `duration` | `integer` | **ใช่*** | - | ความยาววิดีโอที่สร้าง (วินาที) เลือกได้ `4`–`15` |
| `ratio` | `string` | ตามเงื่อนไข | - | สำหรับ Text-to-Video จำเป็นต้องระบุและห้ามเป็น `adaptive`: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16` สำหรับ Image-to-Video จะกำหนดตามภาพนำเข้า (`adaptive`) สำหรับ Reference-to-Video เป็นทางเลือก โดยค่าเริ่มต้นคือ `adaptive` |
| `watermark` / `aigc_watermark` | `boolean` | ไม่ | `false` | `true` เพิ่มลายน้ำ / `false` ไม่เพิ่ม (ทั้งสองฟิลด์ทำงานเหมือนกัน) |
| `callback_url` | `string` | ไม่ | - | URL สำหรับรับการแจ้งเตือนสถานะงาน (Callback) |

\* โปรดส่งค่า `resolution` / `duration` อย่างชัดเจน

---

## 5. ตัวอย่างผลลัพธ์การตอบกลับ

* **การตอบกลับเมื่อส่งงาน**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **การตอบกลับเมื่อตรวจสอบผลลัพธ์ (เสร็จสมบูรณ์)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
