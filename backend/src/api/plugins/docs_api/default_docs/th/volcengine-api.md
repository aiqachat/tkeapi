# คู่มือ API เนทีฟของ Volcengine (Ark)

หากไคลเอนต์ใช้งานพาธคำขอของ Volcengine (Ark) อยู่แล้ว เพียงชี้ Base URL มายังแพลตฟอร์มนี้และใช้ API Key ของแพลตฟอร์มได้ทันทีโดยไม่ต้องเขียน Payload ใหม่เป็นรูปแบบ OpenAI

### 1. การสนทนาและตอบกลับแบบเนทีฟ (Chat & Responses)
* **Endpoint สนทนา**: `/api/v3/chat/completions`
* **Endpoint ตอบกลับแบบเนทีฟ**: `/api/v3/responses`
* **เมธอดคำขอ**: `POST`

รองรับ Request Payload ของ Volcengine (Ark) ดูข้อกำหนดพารามิเตอร์ได้ที่ [เอกสารทางการของ Volcengine (Ark)](https://www.volcengine.com/docs/82379/1298454) [Chat & Responses API](https://www.volcengine.com/docs/82379/1298454)

### 2. อินเทอร์เฟซสร้างรูปภาพแบบเนทีฟ (Image Generations)
* **Endpoint**: `/api/v3/images/generations`
* **เมธอดคำขอ**: `POST`

แนะนำรุ่นความเร็วสูง `doubao-seedream-5-0-flash-260915` หรือรุ่นความละเอียดสูง `doubao-seedream-5-0-pro-260628` (รองรับทั้งภาพเดี่ยว การแยกเลเยอร์ `layer_decomposition` และช่อง Alpha `background`) **หมายเหตุ: ทั้ง Flash และ Pro รองรับเฉพาะภาพเดี่ยว ไม่รองรับภาพชุดและ `sequential_image_generation` (ห้ามตั้งค่า มิฉะนั้นจะเกิดข้อผิดพลาด)** หากต้องการสร้างภาพชุดโปรดใช้ `doubao-seedream-5-0-260128` ดูตัวอย่าง Body ตามสถานการณ์ได้ในเอกสาร "การสร้างรูปภาพ Seedream" [Image API](https://www.volcengine.com/docs/82379/1541523)

### 3. งานสร้างวิดีโอแบบเนทีฟ (Video Studio)
* **ส่งงาน**: `/api/v3/contents/generations/tasks` (`POST`)
* **ตรวจสอบสถานะงาน**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **ยกเลิก/ลบงาน**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **ดูประวัติรายการงาน**: `/api/v3/contents/generations/tasks` (`GET`)

แนะนำ `doubao-seedance-2-5` ค่า `role` ของ `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio` [Video API](https://www.volcengine.com/docs/82379/1520757)

รุ่น 2.5: ความยาว `4`–`30` หรือ `-1`; มัลติโมดอลใช้ `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` คือ `mp4`/`mov` การแก้ไขต้องระบุ `ratio=adaptive` และ `duration=-1`; เฟรมแรก/ต่อความยาวต้องระบุ `ratio=adaptive` ดู Body ตามแต่ละสถานการณ์ได้ในเอกสาร "การสร้างวิดีโอ Seedance" ส่วนรุ่น 2.0 และเก่ากว่าอยู่ที่ท้ายหน้านั้น

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "ตัวละครในภาพอ้างอิงกำลังเดินบนถนนหลังฝนตก"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. สังเคราะห์เสียงและสร้างเสียง (TTS & Audio)
* **Audio Gen 1.5 (ซิงค์)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); ข้อความ, อ้างอิงเสียง/ภาพ/วิดีโอ, แยกแทร็ก (`separate_audio`), พากย์ 30 ภาษา (`dubbing_video`); คิดรายนาทีตาม `usage.duration_ms` 4 เรต (ล้มเหลวฟรี)
* **TTS 3.0 (สตรีม JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); ระบุเสียง 3.0 ในพาธ รองรับ `instructions` และไทม์สแตมป์ คิดตามอักขระ (จีน=2, อื่น=1)
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — ยืนยันด้วย `X-Api-Key` ระบุโมเดลผ่าน `X-Api-Resource-Id` หรือ `model` คืนเฟรม JSON Base64
* **Audio Gen 1.0 (ซิงค์)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); อ้างอิง `references` ตามลำดับด้วย `@音频1`–`@音频3`, ห้ามใช้ภาพร่วมกับเสียง/โทนเสียง คิดรายวินาทีจาก `original_duration`

> [!TIP]
> รับไฟล์เสียงไบนารีตรงใช้ `/v1/audio/speech` ตัวอย่าง `curl` ตารางพารามิเตอร์ และกฎ `@音频N` ดูที่ **[Doubao เสียงและ TTS]({{doc:volc-audio}})**

### 5. อินเทอร์เฟซเวกเตอร์มัลติโมดอล (Multimodal Embeddings)
* **Endpoint**: `/api/v3/embeddings/multimodal` (`POST`)

รองรับ Request Payload เนทีฟของ Volcengine (Ark) สำหรับการสกัดเวกเตอร์คุณลักษณะมัลติโมดอลทั้งภาพและข้อความ เกตเวย์คิดค่าบริการแยกตามการกระจายโทเคนมัลติโมดอล (โทเคนข้อความและโทเคนรูปภาพ) อย่างแม่นยำ

### 6. งานสร้าง 3D แบบเนทีฟ (3D Generation)
* **ส่ง / ตรวจสอบ / ยกเลิก**: Endpoint เนทีฟ `/api/v3/contents/generations/tasks` (`POST`) และ `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) จะแยกเส้นทางอัตโนมัติตามประเภทโมเดล และมีทางเข้าที่รองรับ OpenAI คือ `/v1/3d/generations` และ `/v1/3d/generations/{task_id}`
* **โมเดลที่รองรับ**: `doubao-seed3d-2-0-260328` (ภาพเดี่ยวเป็น 3D), `hyper3d-gen2-260112` (ข้อความ / ภาพเป็น 3D), `hitem3d-2-0-251223` (ภาพ / หลายมุมมองเป็น 3D)
* **พารามิเตอร์สำคัญ**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; ไฟล์ผลลัพธ์จะคืนค่าใน `content.file_url` และคิดค่าใช้จ่ายตาม `usage.completion_tokens`

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> ดูสเปก OpenAI ที่ **[การสร้าง 3D]({{doc:3d}})** และดูตัวอย่าง Seed3D / Hyper3D / Hitem3D พร้อมพจนานุกรมพารามิเตอร์ที่ **[สร้าง 3D Volcengine]({{doc:volc-3d}})**
