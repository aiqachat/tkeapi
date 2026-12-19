# เสียงและ TTS Qwen

รองรับ OpenAI เข้ากันได้ (เสียงไบนารี) และ Alibaba DashScope ดั้งเดิม (JSON เต็มรูปแบบ) [เอกสารทางการ](https://help.aliyun.com/zh/model-studio/qwen-tts)

## ตารางสรุปรุ่นและเส้นทาง

| รุ่น | ความสามารถ | OpenAI เข้ากันได้ (ไบนารี) | DashScope ดั้งเดิม (JSON) | สเปก | การคิดค่าบริการ |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | สังเคราะห์เสียงเร็ว, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | เสียง 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | โทเค็นเข้า/ออก |
| `qwen-audio-3.1-tts-plus` | สังเคราะห์เสียงสื่ออารมณ์สูง, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | เหมือนด้านบน | อักขระ (ไม่ใช่ ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | สร้างเสียงทุกฉาก (สนทนา/เอฟเฟกต์/บรรยากาศ/สเตอริโอ/อ้างอิง ≤3) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | ไม่ต้องระบุเสียงตายตัว; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2 ช่อง | โทเค็นเข้า/ออก |

> [!TIP]
> รับไฟล์เสียงโดยตรงใช้ `POST /v1/audio/speech`; รับ JSON ดั้งเดิม (`request_id`/`output.audio`/`usage`) หรือใช้ DashScope SDK ใช้ `/api/v1/services/audio/tts/SpeechSynthesizer` ยืนยันตัวตน: `Authorization: Bearer sk-your_token`

---

## 1. สังเคราะห์เสียง 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### OpenAI เข้ากันได้ (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "สวัสดี ยินดีต้อนรับสู่ Qwen TTS 3.1",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "นุ่มนวลเป็นธรรมชาติ จังหวะพอดี"
  }'
```
* เปลี่ยนเป็น `qwen-audio-3.1-tts-plus` สำหรับรุ่นสื่ออารมณ์สูง; ไม่ระบุหรือใช้เสียง OpenAI/Doubao จะใช้ `longanhuan_v3.1` อัตโนมัติ; ค่าเริ่มต้น `mp3`/`24000`

### DashScope ดั้งเดิม (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "สวัสดี ยินดีต้อนรับสู่ Qwen TTS 3.1", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "นุ่มนวลเป็นธรรมชาติ จังหวะพอดี" }
  }'
```
* ส่งผ่าน JSON ดั้งเดิม (`request_id`, `output.audio.url`/`data`, `usage`); `plus` ใช้ `usage.characters` ก่อน (ไม่ใช่ ASCII=**2**, ASCII=**1**)

---

## 2. สร้างเสียง (`qwen-audio-3.1-tts-next`)

สร้างบทสนทนาหลายคน เสียงบรรยากาศสเตอริโอ และเอฟเฟกต์ (แนบเสียงอ้างอิงได้ ≤3)

### OpenAI เข้ากันได้ (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "คาเฟ่คืนฝนตก @voice1 พูดอย่างอบอุ่น: ไม่เจอกันนานเลย เสียงเปียโนนุ่มๆ ค่อยๆ ดังขึ้น",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` ไม่บังคับ (≤3); ค่าเริ่มต้น `wav`/`48000`/`channels: 2` (สเตอริโอ, เลือก `1` โมโนได้)

### DashScope ดั้งเดิม (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "ถนนสายฝน @voice1 ถามอย่างสงบ: ยืนยันแผนหรือยัง? @voice2 ยิ้มตอบ: ตรวจครบแล้ว พรุ่งนี้เริ่มเลย",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* แปลง `@音频1`–`@音频3` เป็น `@voice1`–`@voice3` อัตโนมัติ และเติม `@voiceN` นำหน้าให้เมื่อมีเสียงอ้างอิงแต่ไม่ได้ระบุในพรอมต์

---

## 3. ตารางเสียงด่วน

ใช้กับ `flash`/`plus` เท่านั้น (`next` คุมด้วยพรอมต์หรือ `references`) แคตตาล็อกด้านล่างแสดง **Qwen 3.1** เป็นค่าเริ่มต้น ค้นหา คัดลอก และฟังตัวอย่างได้

| หมวดหมู่ | เสียงยอดนิยม (คลิกคัดลอก) |
| :--- | :--- |
| **หญิงภาษาจีน** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **ชายภาษาจีน** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **อังกฤษ / หลายภาษา** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
