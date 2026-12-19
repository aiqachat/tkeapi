# การสร้างวิดีโอ WAN

รองรับมาตรฐาน OpenAI: `POST /v1/video/generations` พาธแบบเนทีฟ: `/api/v1/services/aigc/video-generation/video-synthesis` [API การสร้างวิดีโอ](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- ส่งงาน: `POST /v1/video/generations`
- Polling: `GET /v1/video/generations/{task_id}` หรือ `GET /v1/tasks/{task_id}`

> **โหมดที่ไม่สามารถใช้ร่วมกันได้**: ไม่สามารถใช้เฟรมแรก/เฟรมสุดท้าย (`first_frame` / `last_frame`) ร่วมกับสื่ออ้างอิง (`reference_*`, `file`, `link`) ในคำขอเดียวกันได้

---

## 1. การเชื่อมต่อแบบรองรับ OpenAI (POST)

* **พาธ**: `https://{{domain}}/v1/video/generations`
* **การยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างวิดีโอจากข้อความ (Text-to-Video)

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "สุนัขโกลเด้นรีทรีฟเวอร์วิ่งท่ามกลางใบไม้ร่วงสีทอง ภาพสโลว์โมชันแบบภาพยนตร์ แสงแดดส่องผ่านป่าไม้",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. สร้างวิดีโอจากรูปภาพ (เฟรมแรก / เฟรมแรกและเฟรมสุดท้าย)

1 ภาพ → เฟรมแรก; 2 ภาพ → เฟรมแรกและเฟรมสุดท้าย หรือระบุ `{ "url", "role" }` อย่างชัดเจนก็ได้ (`role` สามารถเขียนเป็น `type` ได้)

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "กล้องค่อย ๆ เคลื่อนเข้าหา ตัวละครหันตัวกลับมาอย่างเป็นธรรมชาติ แสงเงาต่อเนื่อง",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. สร้างวิดีโอโดยอ้างอิงหลายรูปภาพ

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "อ้างอิงรูปลักษณ์ตัวละครจากภาพที่ 1 และฉากถนนจากภาพที่ 2 ถ่ายติดตามอย่างราบรื่น ตัวละครเดินอย่างเป็นธรรมชาติ",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. การอ้างอิงมัลติโมดอล รูปภาพ + วิดีโอ + เสียง

ต้องมีภาพอ้างอิงหรือวิดีโออ้างอิงอย่างน้อย 1 รายการ **ไม่สามารถส่งเฉพาะเสียงเพียงอย่างเดียวได้**

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "การเคลื่อนไหวของตัวละครตามวิดีโออ้างอิง การขยับปากตรงกับเสียงอ้างอิง",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. การอ้างอิงไฟล์ / ลิงก์หน้าเว็บ

`files` และ `links` เป็นฟิลด์ขยายแบบแบนของ OpenAI โดยจะถูกแมปเป็นบทบาท `file` และ `link` โดยค่าเริ่มต้น

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "สร้างวิดีโออธิบายตามเนื้อหาในเอกสารอ้างอิงและหน้าผลิตภัณฑ์",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. ผลลัพธ์การ Polling (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. พจนานุกรมพารามิเตอร์แบบรองรับ OpenAI

| พารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :---: | :--- |
| `model` | `string` | ใช่ | เช่น `wan3.0-video` |
| `prompt` | `string` | ใช่ | คำอธิบายข้อความ |
| `images` / `image_urls` | `array` | ไม่ | ดู "รูปแบบสื่อ" และตาราง `role` ด้านล่าง |
| `videos` | `array` | ไม่ | วิดีโออ้างอิง ค่าเริ่มต้น role `reference_video` |
| `audios` | `array` | ไม่ | เสียงอ้างอิง ค่าเริ่มต้น role `reference_audio` ไม่สามารถใช้เป็นสื่ออ้างอิงเพียงอย่างเดียวได้ |
| `files` | `array` | ไม่ | URL ไฟล์อ้างอิง ค่าเริ่มต้น role `file` |
| `links` | `array` | ไม่ | URL หน้าเว็บอ้างอิง ค่าเริ่มต้น role `link` |
| `resolution` / `size` | `string` | ไม่ | ระดับความคมชัด: `480P` / `720P` / `1080P` (`size` แปลงเป็นตัวพิมพ์ใหญ่อัตโนมัติ) |
| `ratio` | `string` | ไม่ | อัตราส่วนภาพ: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | ไม่ | ความยาว (วินาทีจำนวนเต็ม เช่น `5`, `10`, ค่าเริ่มต้น `5`) |

**รูปแบบสื่อ** (ใช้ได้กับทุกฟิลด์ `images` / `videos` / `audios` / `files` / `links`):

- สตริง URL ล้วน: `"https://..."`
- อ็อบเจกต์พร้อม role: `{ "url": "https://...", "role": "reference_image" }` (`role` สามารถเขียนเป็น `type` ได้)

**ค่าเริ่มต้นของ `role` ตามจำนวน `images`** (เมื่อไม่ได้ระบุชัดเจน):

| จำนวนภาพ | role ค่าเริ่มต้น |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | ทั้งหมดเป็น `reference_image` |

**ค่า `role` ทั้งหมด**:

| role | ฟิลด์ต้นทาง | คำอธิบาย |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | เฟรมแรก |
| `last_frame` | `images` / `image_urls` | เฟรมสุดท้าย |
| `reference_image` | `images` / `image_urls` | ภาพอ้างอิง |
| `reference_video` | `videos` | วิดีโออ้างอิง (ค่าเริ่มต้นของ Wan) |
| `reference_audio` | `audios` | เสียงอ้างอิง |
| `file` | `files` | ไฟล์อ้างอิง |
| `link` | `links` | หน้าเว็บอ้างอิง |

---

## 4. เส้นทางเนทีฟของ Alibaba Bailian (โดยสังเขป)

| ความสามารถ | เส้นทาง |
| :--- | :--- |
| ส่งคำขอสร้างวิดีโอ | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| ตรวจสอบสถานะงาน | `GET /api/v1/tasks/{task_id}` |

Payload ที่มีโครงสร้าง `input` / `parameters` ทางการอยู่แล้วจะถูกส่งต่อโดยตรงโดยไม่ดัดแปลง งานอะซิงโครนัสต้องใช้ `X-DashScope-Async: enable`

---

## 5. ตัวอย่างการตอบกลับ

**การส่งงาน**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**เสร็จสมบูรณ์**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

การ Polling แบบอะซิงโครนัสอาจส่งคืน `"status": "failed"` แม้จะได้ HTTP 200 ดูรายละเอียดเพิ่มเติมได้ที่ [รหัสข้อผิดพลาดและการแก้ไขปัญหาเกตเวย์]({{error_codes_href}})
