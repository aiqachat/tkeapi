# الصوت و TTS Doubao

يدعم المسار المتوافق مع OpenAI (صوت ثنائي) والمسارات الأصلية لـ Volcengine (JSONL/SSE/JSON). [وثائق Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [وثائق 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [وثائق 2.0](https://www.volcengine.com/docs/6561/1598757)

## ملخص النماذج والمسارات

| النموذج | القدرات | متوافق OpenAI (ثنائي) | أصلي Volcengine | الأصوات / الصيغة / السرعة | الفوترة |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (موصى لتوليد الصوت) | حتى 6 دقائق، مراجع صوت/صورة/فيديو، فصل المسارات (≤6)، دبلجة 30 لغة | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6)؛ `wav`/`mp3`/`pcm`/`ogg_opus`؛ `-50`–`100` | `usage.duration_ms` (4 شرائح/دقيقة) |
| `doubao-seed-tts-3.0` (موصى) | 100+ لغة ولهجة، مشاعر، `instructions`، طوابع زمنية | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **3.0 فقط**؛ `mp3`/`ogg_opus`/`pcm`؛ `0.5`–`2.0` | أحرف الإدخال (هان=2، الباقي=1) |
| `seed-tts-2.0` | متعدد اللغات، SSE/Chunked، `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | أصوات 2.0؛ `mp3`/`wav`/`pcm`/`ogg_opus`؛ `-50`–`100` | `usage.text_words` |
| `seed-audio-1.0` | حوار/مؤثرات/محيط (≤120ث)، مراجع صورة/صوت | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | `speaker` 2.0 اختياري (يتطلب `@音频N`)؛ نفسه | ثواني `original_duration` |

> [!TIP]
> اختر `POST /v1/audio/speech` لملف صوتي جاهز؛ واختر `/api/v3/...` لـ Volcengine SDK أو `alignment` أو JSON الخام. المصادقة: `Authorization: Bearer sk-...` أو `X-Api-Key: sk-...` (يفضل `X-Api-Key` في 2.0 الأصلي).

---

## 1. توليد الصوت 1.5 (`doubao-seed-audio-1-5-261128`)

نقطة نهاية متزامنة عبر Volcengine Ark تدعم **النص إلى صوت، المراجع متعددة الوسائط (صوت/صورة/فيديو)، فصل المسارات (≤6)، ودبلجة الفيديو بـ 30 لغة** (حتى 6 دقائق، 10,000 حرف).

### استدعاء سريع متوافق مع OpenAI (`POST /v1/audio/speech`)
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
* `voice` auto-prefixes `speaker://`; flat `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` مع علامة مائية / `false` بدونها، الافتراضي `false`) supported. Default `wav` / `44100` Hz (`40000` removed; `ogg_opus` only `48000`).

### Volcengine Ark الأصلي (`POST /api/v3/contents/generations`)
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
* الفوترة حسب `usage.duration_ms` (تقريب لأقرب ثانية كاملة ثم بالدقيقة؛ لا تتأثر بالسرعة؛ 0 عند الفشل): نص/مرجع بدون فيديو `1.00`، مرجع فيديو `6.00`، دبلجة `4.00`، فصل مسارات `0.35` يوان/دقيقة. صلاحية الروابط 24 ساعة.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### متوافق OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "مرحباً، أهلاً بك في Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "هادئ وطبيعي"
  }'
```
* ملاحظات التوافق: `wav`→`mp3`، `pcm` بلا `bit_rate`، `instructions` نص/مصفوفة؛ يمكن تمرير حقول `output_format`/`voice_settings` مع `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` مباشرة.

### أصلي (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "مرحباً، أهلاً بك في Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["هادئ وطبيعي"] },
    "enable_subtitle": true
  }'
```
* يمرر أحداث JSONL (`ready`/`audio` Base64/`alignment`/`final`)؛ عند ورود `{"event":"error",...}` يُرد الرصيد تلقائياً بتكلفة صفر.

| المعامل | مطلوب | الوصف |
| :--- | :--- | :--- |
| `voice_id` (المسار)/`voice` | **نعم** | معرف صوت 3.0 أو استنساخ (لا يدعم 1.0/2.0) |
| `text` / `input` | **نعم*** | النص (≤10,000 حرف، وسوم مشاعر)؛ متعارض مع `ssml` أصلياً |
| `ssml` | لا | SSML للمسار الأصلي (متعارض مع `text`) |
| `model_id` / `model` | لا* | مطلوب في `/v1/audio/speech` (`doubao-seed-tts-3.0`)؛ اختياري أصلياً (نفس الافتراضي) |
| `language_code` | لا | اللغة/اللهجة، افتراضي `auto` (مثل `zh-CN-x-sichuan`) |
| `output_format` | لا | `format` (`mp3`/`ogg_opus`/`pcm`)، `sample_rate` (`48000` لـ `ogg_opus`، افتراضي `24000`)، `bit_rate` (`64000`/`160000`) |
| `voice_settings` | لا | `speed`/`volume` (`0.5`–`2.0`)، `pitch` (`-12`–`12`)، `instructions` (مصفوفة)، `similarity_boost`، `dialect_boost` |
| `enable_subtitle` | لا | `true` إخراج طوابع `alignment` الزمنية / `false` دون إخراج (الافتراضي `false`، لـ JSONL الأصلي فقط) |

> [!NOTE]
> **حساب 3.0**: الهان/الكانجي = **2**، الباقي = **1**. مثال: `你好，world!` = **11**، `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### متوافق OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "مرحباً، أهلاً بك في Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* يرتبط `speed` بـ `audio_params.speech_rate` (`-50`–`100`، `0` طبيعي، `100`=2x، `-50`=0.5x)؛ يدعم `mix_speaker`.

### أصلي (`SSE` / `Chunked`)
* **المسارات**: `POST /api/v3/tts/unidirectional/sse` (SSE) أو `/api/v3/tts/unidirectional` (Chunked)؛ حدد النموذج عبر `X-Api-Resource-Id` أو `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "مرحباً، أهلاً بك في Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* يمرر إطارات JSON الرسمية (`code: 0/3000` Base64 `data`، `code: 20000000` نهاية مع `usage.text_words`).

---

## 4. توليد الصوت 1.0 (`seed-audio-1.0`)

حوارات ومؤثرات وأصوات محيطة (≤120ث)، الفوترة وفق ثواني `original_duration` (دون تأثر بـ `speech_rate`).

### متوافق OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "المتحدثة أ (هادئة) 声音@音频1\nتحت مطر الليل تهمس أ: وصلنا أخيراً.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* ملاحظات التوافق: `voice` اختياري؛ يدعم `image_url` (≤1) أو `audio_urls` (≤3)، والصورة متعارضة مع الصوت (`400`).

### أصلي (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "المتحدثة أ (هادئة) 声音@音频1\nتحت مطر الليل تهمس أ: وصلنا أخيراً.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| المعامل | مطلوب | الوصف |
| :--- | :--- | :--- |
| `model` | **نعم** | `seed-audio-1.0` (أو ترويسة `X-Api-Resource-Id`) |
| `text_prompt` | **نعم** | النص (≤3000 حرف)؛ **أشر لكل `speaker`/صوت في `references` بالترتيب كـ `@音频1`–`@音频3`** |
| `references` | لا | `{"speaker":"..."}`، `{"image_url":"..."}` (`image_bytes`، ≤1)، `{"audio_url":"..."}` (`audio_data`، ≤3)؛ **الصورة متعارضة مع `speaker`/الصوت** (`400`) |
| `audio_config` | لا | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`)، `sample_rate` (`48000` `ogg_opus`، `40000` `wav`/`pcm`، `44100` `mp3`)، `speech_rate`/`loudness_rate` (`-50`–`100`)، `pitch_rate` (`-12`–`12`) |

* يمرر JSON خام (`audio` Base64 و/أو `url` مؤقت، `original_duration`، `duration`).

### تنبيه: ربط `references` بـ `@音频N` (متعدد المتحدثين)
تمرير `speaker`/صوت دون `@音频N` يسبب `55001309: audio generate internal error`؛ اربطها 1 إلى 1 بالترتيب:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "المتحدث أ (رجل صوت عميق) 声音@音频1، المتحدث ب (رجل صوت أجش) 声音@音频2\nاهتزاز هاتف مع مطر خفيف. أ: \"هل أكدت المقترح؟\" ب: \"جاهز للغد.\" خطوات خفيفة.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. مرجع سريع للأصوات

أصوات 3.0 و 1.0/2.0 غير متوافقة (تُدعم معرفات الاستنساخ). ابحث وانسخ وعاين جميع الأصوات في الدليل أدناه.

| النموذج | أصوات شائعة |
| :--- | :--- |
| **TTS 3.0 (صيني)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (لهجات/إنجليزي)** | كانتوني `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · سيتشوان `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / الصوت 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
