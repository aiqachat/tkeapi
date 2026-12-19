# การเติมคำสนทนา (Chat)

เข้ากันได้กับ OpenAI: `POST /v1/chat/completions` เชื่อมต่อโมเดลภาษาขนาดใหญ่ชั้นนำแบบรวมศูนย์

* **เส้นทาง**: `https://{{domain}}/v1/chat/completions`
* **การยืนยันตัวตน**: `Authorization: Bearer sk-your_token_here`

สำหรับมัลติโมดัล ให้เปลี่ยน `content` จากสตริงเป็นอาร์เรย์ ดู `type` ของแต่ละ part จากตัวอย่างด้านล่าง การรองรับรูปภาพ/เสียง/วิดีโอขึ้นอยู่กับโมเดลที่เลือก

---

## 1. ข้อความล้วน

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "สวัสดี ช่วยแนะนำตัวคุณในหนึ่งประโยค"}
    ],
    "stream": false
  }'
```

---

## 2. มัลติโมดัล: รูปภาพ + ข้อความ

`type: image_url` โดย `url` รองรับ HTTP(S) หรือ `data:image/...;base64,...`

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "ในภาพนี้มีอะไรบ้าง อธิบายโดยสังเขป" },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

หากมีหลายภาพ ให้เพิ่ม `image_url` part ต่อเนื่องกันไป

---

## 3. มัลติโมดัล: เสียง + ข้อความ

รูปแบบที่พบบ่อย 2 แบบ (เลือกตามความสามารถของโมเดล):

**A. สไตล์ OpenAI `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "เสียงนี้กำลังพูดเรื่องอะไร สรุปเป็นภาษาไทย" },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. สไตล์ URL `audio_url` (บางช่องทาง)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "โปรดถอดความและสรุปเสียงนี้" },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> สำหรับการแปลงข้อความเป็นเสียง (TTS) โปรดใช้อินเทอร์เฟซเฉพาะ `POST /v1/audio/speech` ไม่จัดอยู่ในมัลติโมดัลของ `messages` ในแชท

---

## 4. มัลติโมดัล: วิดีโอ + ข้อความ (บางโมเดล)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "สรุปเนื้อหาหลักของวิดีโอนี้" },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. พารามิเตอร์ที่ใช้บ่อย

| พารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | string | ใช่ | รหัสโมเดล |
| `messages` | array | ใช่ | `content`: สตริง หรือ `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | ไม่ | `true` ส่งคืนแบบสตรีม (SSE) / `false` ส่งคืนครั้งเดียว (ค่าเริ่มต้น `false`) |
| `temperature` | number | ไม่ | 0~2 |
| `max_tokens` | integer | ไม่ | ความยาวสูงสุดที่สร้าง |

SDK: ใช้ `openai` ทางการ กำหนด `base_url="https://{{domain}}/v1"` และใส่โทเค็นของแพลตฟอร์มนี้ใน `api_key`
