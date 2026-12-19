# โปรโตคอล MAGI-2 Native & Ark-Compatible

ชี้ Base URL ของ Sand.ai หรือ Ark SDK มายังแพลตฟอร์มนี้และใส่ API key เพื่อเรียกใช้งานได้ทันที [เอกสาร Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. เอนด์พอยต์ทางการ
* **ส่งงานดั้งเดิม Sand.ai**: `POST /v2/generations`
* **ตรวจสอบผลดั้งเดิม Sand.ai**: `GET /v2/generations/{id}`
* **ส่งงานเข้ากันได้กับ Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **ตรวจสอบผลเข้ากันได้กับ Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Header ยืนยันตัวตน**: `Authorization: Bearer sk-your_token_here`

### 2. สถานะและข้อจำกัด
* **Native (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`
* **ข้อจำกัด**: คงที่ `1080p` (เทียบสัดส่วนพื้นที่พิกเซล ≈ `1920×1080`), `4`–`30` วินาที หรือ `-1` อัตโนมัติ, รองรับอัตราส่วน `adaptive`, เปิดเสียงเริ่มต้น, คืนค่า `safetyIdentifier` / `safety_identifier` ตามเดิมเมื่อตรวจสอบ, ใช้ URL `https://` สาธารณะเท่านั้น และห้ามส่ง `watermark`

### 3. ตัวอย่าง

#### A. อ้างอิงหลายสื่อแบบดั้งเดิม (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "นักเต้นชุดผ้าไหมสีแดงร่ายรำในตรอกหินโบราณใต้แสงโคมพร้อมเสียงพิณกู่ฉิน" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. เฟรมต้น-ท้ายแบบ Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "หมอกยามเช้าค่อยๆ จางลง ขณะกล้องเคลื่อนสู่ทะเลสาบกลางหุบเขาใต้แสงแดด" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> สำหรับ Ark SDK ให้ตั้ง `base_url` เป็น `https://{{domain}}/compatible/ark/api/v3` และตรวจสอบสถานะผ่าน `GET /v2/generations/{id}` หรือ `/compatible/ark/api/v3/contents/generations/tasks/{id}` ดูตารางพารามิเตอร์ทั้งหมดได้ที่ **[สร้างวิดีโอ MAGI-2]({{doc:magi-video}})**
