# สร้างวิดีโอ MAGI-2

โมเดลวิดีโอพร้อมเสียง `magi-2` ของ Sand.ai รองรับ **1080p, ความยาวจำนวนเต็ม 4–30 วินาที และเสียงซิงค์เริ่มต้น** ครอบคลุมทั้งข้อความเป็นวิดีโอ เฟรมต้น/ท้าย และการอ้างอิงหลายสื่อ (ภาพ วิดีโอ เสียง)

* **OpenAI-Compatible**: ส่ง `POST /v1/video/generations`, ตรวจสอบ `GET /v1/video/generations/{task_id}` (หรือ `/v1/tasks/{task_id}`)
* **Sand.ai Native**: ส่ง `POST /v2/generations`, ตรวจสอบ `GET /v2/generations/{id}`
* **Sand.ai Ark**: ส่ง `POST /compatible/ark/api/v3/contents/generations/tasks`, ตรวจสอบ `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (ดู **[API ดั้งเดิมของ MAGI-2]({{doc:magi-native}})**)

> [!NOTE]
> * **ค่าเริ่มต้น**: ความละเอียดคงที่ `1080p` (คำนวณสัดส่วนตามพื้นที่พิกเซลเทียบเท่า ≈ `1920×1080`), ความยาว `4`–`30` วินาที หรือ `-1` อัตโนมัติ (เริ่มต้น `5`), `generate_audio` / `generateAudio` เริ่มต้น `true`
> * **สื่ออ้างอิง**: ต้องเป็น URL `https://` สาธารณะ (≤ 10 ภาพ, ≤ 5 วิดีโอรวม ≤ 30s, ≤ 5 เสียงรวม ≤ 30s)
> * **เฟรมต้น/ท้าย vs หลายภาพ**: ส่ง 1 ภาพหรือระบุ `role: "first_frame"` / `"last_frame"` ใน `images` สำหรับควบคุมเฟรม; ≥ 2 URL ปกติ (หรือ `role: "reference_image"`) จะเป็นอ้างอิงหลายภาพ
> * **ห้ามส่ง `watermark`**: โปรโตคอลทางการไม่รับ `watermark` และคืนลิงก์ตรงพร้อมใช้งานทันที

---

## 1. ส่งงานสร้างวิดีโอ (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Header ยืนยันตัวตน**: `Authorization: Bearer sk-your_token_here`

### A. ข้อความเป็นวิดีโอ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "ถนนโตเกียวสไตล์ไซเบอร์พังก์ในคืนฝนตก แสงนีออนสะท้อนบนถนนเปียก กล้องเคลื่อนไปข้างหน้าอย่างช้าๆ พร้อมเสียงฝนและเมืองยามค่ำคืน",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. เฟรมต้น / ท้าย
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "เปลี่ยนฉากอย่างนุ่มนวลจากยอดเขาหิมะยามเช้าสู่ทะเลเมฆสีทองยามอาทิตย์ตก กล้องค่อยๆ ยกสูงขึ้นพร้อมเสียงลมอ่อนๆ",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. อ้างอิงหลายสื่อ
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "คงรูปลักษณ์ตัวละครจากภาพอ้างอิงและจังหวะการเคลื่อนกล้องจากวิดีโออ้างอิง เดินบนทางเดินไม้ริมทะเลพร้อมท่วงทำนองจากเสียงอ้างอิง",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. ตรวจสอบผลลัพธ์ (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. ตารางพารามิเตอร์

| เข้ากันได้ OpenAI | Sand.ai ดั้งเดิม (`/v2/generations`) | Ark เข้ากันได้ (`/compatible/ark/...`) | ชนิด | จำเป็น | ค่าเริ่มต้น | คำอธิบายและข้อจำกัด |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **ใช่** | - | รหัสโมเดล เช่น `magi-2` |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | ตามเงื่อนไข | - | คำอธิบายฉากและการเคลื่อนไหว (สูงสุด 15,000 ตัวอักษร; จำเป็นสำหรับข้อความเป็นวิดีโอ, ไม่บังคับใน Ark ทางการเมื่อมีสื่อ/เฟรม แต่บางช่องทางตัวกลางยังบังคับ) |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | ไม่ | - | URL ภาพหรือออบเจ็กต์ `{url, role}` (สูงสุด 10 ภาพ; 1 ภาพ = เฟรมต้น, รองรับ `first_frame` / `last_frame` / `reference_image`, ≥ 2 URL ปกติ = อ้างอิงหลายภาพ) |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | ไม่ | - | URL วิดีโออ้างอิง (สูงสุด 5 คลิป; คลิปละ 2–30s, รวม ≤ 30s) |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | ไม่ | - | URL เสียงอ้างอิง (สูงสุด 5 คลิป; รวม ≤ 30s) |
| `duration` | `duration` | `duration` | `integer` | ไม่ | `5` | ความยาววิดีโอเป็นวินาที (จำนวนเต็ม `4`–`30` หรือ `-1` แบบปรับอัตโนมัติ) |
| `ratio` | `aspectRatio` | `ratio` | `string` | ไม่ | `"16:9"` | อัตราส่วน: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` หรือ `"adaptive"` (เนทีฟรองรับ `w:h`) |
| `resolution` | `resolution` | `resolution` | `string` | ไม่ | `"1080p"` | ความละเอียด (รองรับเฉพาะ `"1080p"`; เทียบสัดส่วนพื้นที่พิกเซล เช่น `21:9` ≈ `2206×946`) |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | ไม่ | `true` | `true` สร้างเสียง / `false` ไม่มีเสียง |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | ไม่ | `false` | `true` เปิด / `false` ปิดการปรับปรุงพรอมต์ |
| `seed` | `seed` | `seed` | `integer` | ไม่ | `-1` | ค่าสุ่ม (`-1` สุ่ม หรือ `0`–`4294967295`) |
| - | - | `omni_reference_task_type` | `string` | ไม่ | - | โหมดอ้างอิงหลายสื่อ (ตัวเลือกเสริมใน Ark เช่น `"auto"`) |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | ไม่ | - | รหัสยืนยันความปลอดภัยผู้ใช้ปลายทาง (ASCII 1–64 ตัวไม่มีช่องว่าง คืนค่าเดิมเมื่อตรวจสอบผล) |

---

## 4. ตัวอย่างผลลัพธ์

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
