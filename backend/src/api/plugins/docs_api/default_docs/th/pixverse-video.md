# สร้างวิดีโอ PixVerse V7

โมเดลสร้างวิดีโอ PixVerse V7 (`pixverse-v7-jm`) รองรับการสร้างวิดีโอจากข้อความ ภาพเฟรมแรก และการอ้างอิงแบบมัลติโมดัล (ภาพ / วิดีโอ / เสียง) ผ่านโปรโตคอลที่เข้ากันได้กับ OpenAI แบบอะซิงโครนัส

- **เข้ากันได้กับ OpenAI**: ส่งงานที่ `POST /v1/video/generations`, ตรวจสอบผลลัพธ์ที่ `GET /v1/video/generations/{task_id}` (หรือ `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **ค่าเริ่มต้นและขอบเขตที่รองรับ**: ค่าเริ่มต้น `resolution: "720p"` (รองรับ `480p`, `720p`, `1080p`, `2k`; **ไม่รองรับ `4k`**), `ratio: "16:9"` (รองรับ `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **ไม่รองรับ `adaptive`**), `duration: 5` (จำนวนเต็ม `4`–`60` วินาที)
> - **ข้อจำกัดโหมดและสื่อ**: **ไม่รองรับเฟรมสุดท้าย (`last_frame`)** โหมดเฟรมแรกใช้ภาพได้เพียง 1 ภาพและห้ามใช้ร่วมกับสื่ออ้างอิง ใน `images` หากส่ง 1 URL ปกติจะถือเป็น `first_frame` ส่วน 2+ URL หรือเมื่อส่งร่วมกับ `videos`/`audios` จะปรับเป็น `reference_image` อัตโนมัติ (หากใช้ภาพอ้างอิงเพียง 1 ภาพโดยไม่มีวิดีโอ/เสียง ต้องระบุ `{ "url": "...", "role": "reference_image" }` ชัดเจน) สื่ออ้างอิงทั้ง 3 ประเภทรวมกัน ≤ 40 รายการ (ภาพ ≤ 30, วิดีโอ ≤ 5 คลิป คลิปละ 3–30 วินาที รวม ≤ 30 วินาที, เสียง ≤ 5 แทร็ก แทร็กละ 3–30 วินาที รวม < 30 วินาที และห้ามส่งเสียงเดี่ยว) URL สาธารณะต้องดาวน์โหลดได้โดยตรงไม่ต้องยืนยันตัวตน
> - **การคิดค่าบริการและอายุลิงก์**: คิดค่าบริการตาม `(ความยาวเอาต์พุต + ความยาววิดีโออ้างอิงรวม) × ราคาต่อวินาทีของความละเอียด` (เฟรมแรก ภาพอ้างอิง และเสียงอ้างอิงไม่คิดค่าบริการ) เมื่อส่ง `videos` ค่า `usage` เมื่อเสร็จสิ้นจะคืน `input_video_duration`, `output_video_duration` และ `duration` รวมทั้งหมด ลิงก์วิดีโอผลลัพธ์เก็บได้สูงสุด 72 ชั่วโมง โปรดดาวน์โหลดเก็บทันทีเมื่อเสร็จสิ้น

---

## 1. ส่งงานสร้างวิดีโอ (POST)

### A. สร้างวิดีโอจากข้อความ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "พระอาทิตย์ตกริมทะเล คลื่นซัดเข้าหาโขดหิน กล้องแพนด้านข้างอย่างช้าๆ แสงเงาระดับภาพยนตร์",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. สร้างวิดีโอจากภาพเฟรมแรก
> รองรับภาพเฟรมแรกเพียง 1 ภาพเท่านั้น และห้ามใช้ร่วมกับภาพอ้างอิง วิดีโอ หรือเสียง (ไม่รองรับ `last_frame`)

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "ตัวละครหันกลับมาแล้วเดินตรงเข้าหากล้องในแสงธรรมชาติ",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. สร้างวิดีโอแบบอ้างอิงมัลติโมดัล (ภาพ + วิดีโอ + เสียง)
> ห้ามส่งเสียงเพียงอย่างเดียว ต้องใช้ร่วมกับ `images` หรือ `videos`

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "ใช้ตัวละครจากภาพอ้างอิง เดินตามมุมกล้องจากวิดีโออ้างอิงและจังหวะเสียงบนถนนยามค่ำคืนที่ฝนตก",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. ตรวจสอบสถานะงาน (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. ตารางพารามิเตอร์

| พารามิเตอร์ | ประเภท | จำเป็น | ค่าเริ่มต้น | คำอธิบาย |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **ใช่** | - | รหัสโมเดล เช่น `pixverse-v7-jm` |
| `prompt` | `string` | **ใช่** | - | ข้อความ Prompt สูงสุด 20,000 ตัวอักษร |
| `images` / `image_urls` | `array` | ไม่ | - | เฟรมแรก (1 ภาพ) หรือภาพอ้างอิง (≤ 30 ภาพ, URL/Base64); 1 URL เริ่มเป็น `first_frame`, 2+ หรือมีวิดีโอ/เสียงเป็น `reference_image`; ภาพอ้างอิงเดี่ยวให้ระบุ `role: "reference_image"`; ไม่รองรับ `last_frame` |
| `videos` | `array` | ไม่ | - | อาร์เรย์ URL HTTP/HTTPS สาธารณะของวิดีโออ้างอิง (≤ 5 คลิป, คลิปละ 3–30s, รวม ≤ 30s) |
| `audios` | `array` | ไม่ | - | อาร์เรย์ URL HTTP/HTTPS สาธารณะของเสียงอ้างอิง (≤ 5 แทร็ก, แทร็กละ 3–30s, รวม < 30s; ต้องคู่กับ `images` หรือ `videos`, ไม่คิดค่าบริการ) |
| `resolution` | `string` | ไม่ | `"720p"` | ความละเอียด: `480p`, `720p`, `1080p`, `2k` (ไม่รองรับ `4k`) |
| `ratio` | `string` | ไม่ | `"16:9"` | อัตราส่วน: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (ไม่รองรับ `adaptive`) |
| `duration` | `integer` | ไม่ | `5` | ความยาววิดีโอผลลัพธ์เป็นจำนวนเต็มวินาที (`4`–`60`) |
| `callback_url` | `string` | ไม่ | - | URL สำหรับรับผลลัพธ์แบบอะซิงโครนัส (HTTPS ที่เข้าถึงได้สาธารณะ) |

---

## 4. ตัวอย่างผลลัพธ์

**ส่งงาน**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**เสร็จสิ้น** (เช่น สร้าง 8s + วิดีโออ้างอิง 6s):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

การ Polling แบบอะซิงโครนัสอาจส่งคืน `"status": "failed"` แม้จะได้ HTTP 200 ดูรายละเอียดเพิ่มเติมได้ที่ [รหัสข้อผิดพลาดและการแก้ไขปัญหาเกตเวย์]({{error_codes_href}})