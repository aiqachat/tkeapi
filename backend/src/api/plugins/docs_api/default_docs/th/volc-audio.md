# เสียงและ TTS Doubao

รองรับทั้งแบบ OpenAI (เสียงไบนารี) และเส้นทางดั้งเดิม Volcengine (JSONL/SSE/JSON) [เอกสาร Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [เอกสาร 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [เอกสาร 2.0](https://www.volcengine.com/docs/6561/1598757)

## สรุปโมเดลและเส้นทาง

| โมเดล | จุดเด่น | แบบ OpenAI (ไบนารี) | ดั้งเดิม Volcengine | เสียง / รูปแบบ / ความเร็ว | ค่าบริการ |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (แนะนำสร้างเสียง) | สูงสุด 6 นาที, อ้างอิงเสียง/ภาพ/วิดีโอ, แยกแทร็ก (≤6), พากย์วิดีโอ 30 ภาษา | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 เรต/นาที) |
| `doubao-seed-tts-3.0` (แนะนำ) | 100+ ภาษา/สำเนียง, แท็กอารมณ์, `instructions`, ไทม์สแตมป์ | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **เฉพาะ 3.0**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | ตัวอักษรขาเข้า (จีน=2, อื่น=1) |
| `seed-tts-2.0` | หลายภาษาคลาสสิก, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | เสียง 2.0; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.text_words` ต้นทาง |
| `seed-audio-1.0` | บทสนทนา/เอฟเฟกต์/บรรยากาศ (≤120วิ), อ้างอิงภาพ/เสียง | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | เลือก `speaker` 2.0 (อ้าง `@音频N`); เหมือนกัน | วินาที `original_duration` |

> [!TIP]
> ต้องการไฟล์เสียงพร้อมเล่นเลือก `POST /v1/audio/speech`; ใช้ Volcengine SDK หรือต้องการ `alignment`/JSON ดิบเลือก `/api/v3/...` ยืนยันตัวตนด้วย `Authorization: Bearer sk-...` หรือ `X-Api-Key: sk-...` (2.0 ดั้งเดิมแนะนำ `X-Api-Key`)

---

## 1. สร้างเสียง 1.5 (`doubao-seed-audio-1-5-261128`)

ปลายทางแบบซิงโครนัสของ Volcengine Ark รองรับ **ข้อความเป็นเสียง, อ้างอิงหลายรูปแบบ (เสียง/ภาพ/วิดีโอ), แยกแทร็กเสียง (≤6) และพากย์วิดีโอ 30 ภาษา** (สูงสุด 6 นาที, 10,000 ตัวอักษร)

### เรียกใช้งานด่วนแบบ OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "Female narrator (@音频1): [0.5s:5.0s] Welcome to Doubao Seed Audio 1.5.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` auto-prefixes `speaker://`; flat `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` เพิ่มลายน้ำ / `false` ไม่เพิ่ม, ค่าเริ่มต้น `false`) supported. Default `wav` / `44100` Hz (`40000` removed; `ogg_opus` only `48000`).

### Volcengine Ark Native (`POST /api/v3/contents/generations`)
```bash
# Multimodal ref (reference_audio / reference_image / reference_video), Stem Separation (role: "separate_audio"), or Video Dubbing (role: "dubbing_video" + dubbing_config)
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "Use @音频1 voice with gentle rain ambience: We finally arrived." },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* คิดค่าบริการตาม `usage.duration_ms` (ปัดขึ้นเป็นวินาทีเต็มแล้วคำนวณต่อนาที ไม่คิดเงินเมื่อผิดพลาด): ข้อความ/อ้างอิงไม่รวมวิดีโอ `1.00`, อ้างอิงวิดีโอ `6.00`, พากย์วิดีโอ `4.00`, แยกแทร็ก `0.35` หยวน/นาที URL มีอายุ 24 ชม.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### แบบ OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "สวัสดี ยินดีต้อนรับสู่ Doubao Seed TTS 3.0",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "นุ่มนวลและเป็นธรรมชาติ"
  }'
```
* โน้ตแบบ OpenAI: `wav`→`mp3`, `pcm` ไม่ใส่ `bit_rate`, `instructions` รับสตริง/อาเรย์ และส่งฟิลด์ `output_format`/`voice_settings` กับ `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` แบบแบนได้

### ดั้งเดิม (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "สวัสดี ยินดีต้อนรับสู่ Doubao Seed TTS 3.0",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["นุ่มนวลและเป็นธรรมชาติ"] },
    "enable_subtitle": true
  }'
```
* ส่งผ่านสตรีม JSONL (`ready`/`audio` Base64/`alignment`/`final`); หากพบ `{"event":"error",...}` คืนเงินอัตโนมัติ (0 บาท)

| พารามิเตอร์ | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- |
| `voice_id` (พาธ)/`voice` | **ใช่** | รหัสเสียง 3.0 หรือโคลน (ไม่รองรับ 1.0/2.0) |
| `text` / `input` | **ใช่*** | ข้อความ (≤10,000 ตัวอักษร, แท็กอารมณ์); เส้นทางดั้งเดิมห้ามใช้ร่วม `ssml` |
| `ssml` | ไม่ | SSML บนเส้นทางดั้งเดิม (ใช้แทน `text`) |
| `model_id` / `model` | ไม่* | จำเป็นบน `/v1/audio/speech` (`doubao-seed-tts-3.0`); ดั้งเดิมละได้ (ค่าเริ่มต้นเดียวกัน) |
| `language_code` | ไม่ | รหัสภาษา/สำเนียง เริ่มต้น `auto` (เช่น `zh-CN-x-sichuan`) |
| `output_format` | ไม่ | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` สำหรับ `ogg_opus`, เริ่มต้น `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | ไม่ | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (อาเรย์), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | ไม่ | `true` ส่งออกไทม์สแตมป์ `alignment` / `false` ไม่ส่งออก (ค่าเริ่มต้น `false`, เฉพาะ JSONL ดั้งเดิม) |

> [!NOTE]
> **นับอักษร 3.0**: อักษรจีน/คันจิ = **2**, อื่นๆ = **1** ตัวอย่าง: `你好，world!` = **11**, `日本のアニメ` = **8**

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### แบบ OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "สวัสดี ยินดีต้อนรับสู่ Doubao TTS 2.0",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` แปลงเป็น `audio_params.speech_rate` (`-50`–`100`, `0` ปกติ, `100`=2x, `-50`=0.5x) และรองรับ `mix_speaker`

### ดั้งเดิม (`SSE` / `Chunked`)
* **พาธ**: `POST /api/v3/tts/unidirectional/sse` (SSE) หรือ `/api/v3/tts/unidirectional` (Chunked); ระบุโมเดลที่ `X-Api-Resource-Id` หรือ `model`
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "สวัสดี ยินดีต้อนรับสู่ Doubao TTS 2.0",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* ส่งผ่านเฟรม JSON ต้นฉบับ (`code: 0/3000` มี Base64 `data`, `code: 20000000` จบพร้อม `usage.text_words`)

---

## 4. สร้างเสียง 1.0 (`seed-audio-1.0`)

สร้างบทสนทนา เอฟเฟกต์ หรือเสียงบรรยากาศ (≤120วิ) คิดตามวินาที `original_duration` (ไม่ขึ้นกับ `speech_rate`)

### แบบ OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "ผู้พูด A (เสียงหญิงนุ่ม) 声音@音频1\nท่ามกลางฝนยามดึก ผู้พูด A กระซิบ: มาถึงแล้ว",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* โน้ตแบบ OpenAI: `voice` ไม่บังคับ รองรับ `image_url` (≤1) หรือ `audio_urls` (≤3) โดยภาพห้ามใช้ร่วมกับเสียง (`400`)

### ดั้งเดิม (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "ผู้พูด A (เสียงหญิงนุ่ม) 声音@音频1\nท่ามกลางฝนยามดึก ผู้พูด A กระซิบ: มาถึงแล้ว",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| พารามิเตอร์ | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- |
| `model` | **ใช่** | `seed-audio-1.0` (หรือหัว `X-Api-Resource-Id`) |
| `text_prompt` | **ใช่** | พรอมต์ (≤3000 อักษร); **อ้างอิงทุก `speaker`/เสียงใน `references` ตามลำดับเป็น `@音频1`–`@音频3`** |
| `references` | ไม่ | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **ภาพห้ามใช้ร่วม `speaker`/เสียง** (`400`) |
| `audio_config` | ไม่ | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` สำหรับ `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* ส่งผ่าน JSON ดิบ (`audio` Base64 และ/หรือ `url` ชั่วคราว, `original_duration`, `duration`)

### ข้อควรระวัง: ผูก `references` ด้วย `@音频N` (หลายผู้พูด)
ส่ง `speaker`/เสียงโดยไม่เขียน `@音频N` จะได้ `55001309: audio generate internal error`; อ้างอิง 1 ต่อ 1 ตามลำดับ:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "ผู้พูด A (ชายเสียงทุ้ม) 声音@音频1, ผู้พูด B (ชายเสียงแหบ) 声音@音频2\nโทรศัพท์สั่นกลางสายฝน ผู้พูด A ถาม: \"ยืนยันข้อเสนอหรือยัง?\" ผู้พูด B ตอบ: \"เรียบร้อย พร้อมสำหรับพรุ่งนี้\" เสียงฝีเท้าเบาๆ",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. รหัสเสียงแนะนำ

เสียง 3.0 และ 1.0/2.0 ใช้ร่วมกันไม่ได้ (รองรับ Voice Clone ID) ค้นหา คัดลอก และฟังตัวอย่างครบทั้งหมดด้านล่าง

| โมเดล | เสียงยอดนิยม |
| :--- | :--- |
| **TTS 3.0 (จีน)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (ถิ่น/อังกฤษ)** | กวางตุ้ง `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · เสฉวน `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Audio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
