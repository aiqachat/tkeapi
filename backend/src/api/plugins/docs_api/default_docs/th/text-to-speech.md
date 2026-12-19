# API แปลงข้อความเป็นเสียงพูด (Text-to-Speech)

เอ็นด์พอยต์สังเคราะห์เสียงพูดที่รองรับมาตรฐาน OpenAI: `POST /v1/audio/speech`

### 1. เอ็นด์พอยต์สังเคราะห์เสียง
* **พาธ**: `/v1/audio/speech`
* **เมธอด**: `POST`
* **การยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

#### พารามิเตอร์คำขอ
| พารามิเตอร์ | ชนิด | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | `string` | ใช่ | ชื่อโมเดล TTS เช่น `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (รองรับ Model ID เสียงจากผู้ให้บริการอื่นที่เชื่อมต่อในระบบด้วย) |
| `input` | `string` | ใช่ | ข้อความที่ต้องการแปลงเป็นเสียงพูด ความยาวสูงสุดขึ้นอยู่กับข้อกำหนดของแต่ละโมเดล |
| `voice` | `string` | ใช่ | รหัสเสียงพูด: เสียงมาตรฐาน OpenAI (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) หรือ Voice ID ของผู้ให้บริการที่เลือก |
| `response_format` | `string` | ไม่ | รูปแบบไฟล์เสียงขาออก: `mp3` (ค่าเริ่มต้น), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | ไม่ | ตัวคูณความเร็วในการพูด (ช่วงมาตรฐาน OpenAI `0.25`–`4.0`, ค่าเริ่มต้น `1.0`) |
| `instructions` | `string` | ไม่ | ตัวเลือกเสริม คำสั่งกำหนดโทนเสียงและอารมณ์ด้วยภาษาธรรมชาติ (สำหรับโมเดลที่รองรับ เช่น `gpt-4o-mini-tts`) |

#### ตัวอย่างการเรียกใช้
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "สวัสดีครับ ยินดีต้อนรับสู่บริการแปลงข้อความเป็นเสียงพูดแบบครบวงจร",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> เอ็นด์พอยต์นี้ส่งคืนสตรีมเสียงไบนารีโดยตรง (`Content-Type` เป็น `audio/mpeg` หรือ MIME ตามรูปแบบที่เลือก) สามารถบันทึกเป็นไฟล์เสียงและเปิดฟังได้ทันที

> [!TIP]
> ตัวอย่างและพารามิเตอร์ของโมเดลเสียง Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) ดูที่ **[Doubao เสียงและ TTS]({{doc:volc-audio}})**
> ตัวอย่างและพารามิเตอร์ของโมเดลเสียง Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) ดูที่ **[เสียงและ TTS Qwen]({{doc:qwen-audio}})**
